//! Eigene Änderungen an Kontakten über die allgemeine Outbox (`pending_op`):
//! Anlegen, Ändern und Löschen.
//!
//! - Jede Änderung wirkt sofort lokal. Neue Kontakte tragen lokal die ID
//!   `local:<Änderung>`; danach gelten spätere Änderungen dem Kontakt mit
//!   seiner ID beim Anbieter.
//! - Ändern vor dem ersten Versuch fließt ins Anlegen oder in die noch
//!   wartende Änderung ein; Löschen vor dem ersten Versuch eines neuen
//!   Kontakts braucht gar keinen Aufruf.
//! - Graph kennt bei Kontakten keine `transactionId`. Jeder neue Kontakt
//!   trägt deshalb die eigene MAPI-Eigenschaft der Outbox mit der ID der
//!   Änderung; ging die Antwort verloren, findet der nächste Versuch ihn
//!   darüber wieder, statt einen zweiten anzulegen.
//! - Solange eine Änderung aussteht, überschreibt der Abgleich den Kontakt
//!   nicht. Danach gilt er, wie der Anbieter ihn zurückgibt: Bei Konflikten
//!   gewinnt die letzte Änderung.
//! - Gibt es den Kontakt beim Anbieter nicht mehr, verschwindet er
//!   auch lokal.
//! - Verwerfen holt den Kontakt beim Anbieter neu, damit lokal wieder sein
//!   Stand gilt; ohne Verbindung bleibt die Änderung stehen. Ein neuer
//!   Kontakt verschwindet samt seinen Änderungen.

use super::pending::Step;
use super::{SyncError, with_retry};
use crate::db::{self, Db, LOCAL_PREFIX, NewPendingOp, PendingOp};
use crate::model::{Contact, ContactFields, ContactFolder, ContactOp, PendingChange};
use crate::provider::{ContactsProvider, ProviderError};
use crate::texts;

/// Ein neuer Kontakt: lokal unter `local:<op_id>` im Ordner `local_folder`
/// sofort sichtbar, beim Anbieter angelegt mit dem nächsten Lauf. Ohne
/// `folder_id` landet er im Standardordner, auch wenn dessen ID noch nicht
/// bekannt ist. Gibt die lokale ID zurück.
pub async fn queue_create(
    db: &Db,
    account_id: &str,
    op_id: &str,
    folder_id: Option<&str>,
    local_folder: &str,
    fields: ContactFields,
    label: &str,
) -> sqlx::Result<String> {
    let target = db::local_event_id(op_id);
    let mut tx = db::begin_write(db).await?;
    db::upsert_contact(
        &mut tx,
        account_id,
        &fields.to_contact(&target, local_folder),
    )
    .await?;
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &target,
            calendar_id: None,
            label,
            op: &PendingChange::Contact(ContactOp::Create {
                folder_id: folder_id.map(str::to_owned),
                fields,
            }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(target)
}

/// Ändert die gesetzten Felder eines Kontakts. Wartet noch das Anlegen oder
/// eine frühere Änderung, ohne unterwegs zu sein, fließen die Felder dort ein.
pub async fn queue_update(
    db: &Db,
    account_id: &str,
    op_id: &str,
    contact: &Contact,
    fields: ContactFields,
    label: &str,
) -> sqlx::Result<()> {
    let target = contact.id.as_str();
    let mut tx = db::begin_write(db).await?;
    db::upsert_contact(
        &mut tx,
        account_id,
        &fields.to_contact(target, &contact.folder_id),
    )
    .await?;

    if target.starts_with(LOCAL_PREFIX)
        && let Some(create) = db::create_op_for_target(&mut tx, account_id, target).await?
        && let PendingChange::Contact(ContactOp::Create {
            folder_id,
            fields: mut created,
        }) = create.op
    {
        created.merge(&fields);
        let merged = PendingChange::Contact(ContactOp::Create {
            folder_id,
            fields: created,
        });
        if db::merge_into_unstarted_create(&mut tx, account_id, target, &merged, label).await? {
            return tx.commit().await;
        }
    }
    if let Some(waiting) = db::last_unstarted_op(&mut tx, account_id, target, "update").await?
        && let PendingChange::Contact(ContactOp::Update {
            fields: mut earlier,
        }) = waiting.op
    {
        earlier.merge(&fields);
        let merged = PendingChange::Contact(ContactOp::Update { fields: earlier });
        if db::replace_unstarted_op(&mut tx, account_id, &waiting.id, &merged, label).await? {
            return tx.commit().await;
        }
    }

    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: target,
            calendar_id: None,
            label,
            op: &PendingChange::Contact(ContactOp::Update { fields }),
        },
    )
    .await?;
    tx.commit().await
}

/// Löscht einen Kontakt. Einen neuen, den der Anbieter noch nicht kennt,
/// gibt es danach einfach nicht; wartende Änderungen erübrigen sich.
pub async fn queue_delete(
    db: &Db,
    account_id: &str,
    op_id: &str,
    contact: &Contact,
    label: &str,
) -> sqlx::Result<()> {
    let target = contact.id.as_str();
    let mut tx = db::begin_write(db).await?;
    db::delete_contact(&mut tx, account_id, target).await?;
    if target.starts_with(LOCAL_PREFIX)
        && db::drop_unstarted_target(&mut tx, account_id, target).await?
    {
        return tx.commit().await;
    }
    db::drop_unstarted_ops_of_kind(&mut tx, account_id, target, "update").await?;
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: target,
            calendar_id: None,
            label,
            op: &PendingChange::Contact(ContactOp::Delete),
        },
    )
    .await?;
    tx.commit().await
}

/// Schickt eine Änderung an einem Kontakt an den Anbieter und übernimmt das
/// Ergebnis. Gibt bei neuen Kontakten deren ID beim Anbieter zurück.
pub(super) async fn apply<P: ContactsProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op: &PendingOp,
    contact_op: &ContactOp,
    target: &str,
) -> Result<Option<String>, Step> {
    match contact_op {
        ContactOp::Create { .. } => create(db, provider, account_id, op).await.map(Some),
        ContactOp::Update { .. } => {
            let Some(ContactOp::Update { fields }) = start(db, account_id, op).await? else {
                return Err(no_content());
            };
            let updated = provider.update_contact(target, &fields).await?;
            finish(db, account_id, op, target, updated).await?;
            Ok(None)
        }
        ContactOp::Delete => {
            provider.delete_contact(target).await?;
            let mut tx = db::begin_write(db).await?;
            db::delete_op(&mut tx, account_id, &op.id).await?;
            tx.commit().await?;
            Ok(None)
        }
    }
}

fn no_content() -> Step {
    Step::Provider(ProviderError::InvalidResponse(
        texts::provider::change_without_content().into(),
    ))
}

/// Merkt, dass die Änderung unterwegs ist, und liest ihren Inhalt neu: Bis
/// dahin durften spätere Änderungen ihn noch ersetzen.
async fn start(db: &Db, account_id: &str, op: &PendingOp) -> Result<Option<ContactOp>, Step> {
    if !op.started {
        db::mark_op_started(db, account_id, &op.id).await?;
    }
    let current = db::get_pending_op(db, account_id, &op.id)
        .await?
        .map(|o| o.op)
        .unwrap_or_else(|| op.op.clone());
    Ok(match current {
        PendingChange::Contact(contact_op) => Some(contact_op),
        _ => None,
    })
}

/// Entfernt die erledigte Änderung und speichert den Kontakt, wie der
/// Anbieter ihn danach meldet, sofern keine weitere Änderung an ihm
/// aussteht. Ohne Kontakt gibt es ihn beim Anbieter nicht mehr.
async fn finish(
    db: &Db,
    account_id: &str,
    op: &PendingOp,
    target: &str,
    contact: Option<Contact>,
) -> Result<(), Step> {
    let stored_folder = db::get_contact(db, account_id, target)
        .await?
        .map(|c| c.folder_id);
    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    match contact {
        Some(mut contact) => {
            if contact.folder_id.is_empty() {
                contact.folder_id = stored_folder.unwrap_or_default();
            }
            if !db::has_pending_op(&mut tx, account_id, &contact.id).await? {
                db::upsert_contact(&mut tx, account_id, &contact).await?;
            }
        }
        None => db::delete_contact(&mut tx, account_id, target).await?,
    }
    tx.commit().await?;
    Ok(())
}

/// Legt einen neuen Kontakt beim Anbieter an, oder findet ihn über die
/// Markierung, wenn ein früherer Versuch ihn schon angelegt hat, und ersetzt
/// die lokale Kopie.
async fn create<P: ContactsProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op: &PendingOp,
) -> Result<String, Step> {
    let sent_before = op.started;
    let Some(ContactOp::Create { folder_id, fields }) = start(db, account_id, op).await? else {
        return Err(no_content());
    };
    let folder = folder_id.as_deref();
    let existing = if sent_before {
        provider.find_contact_by_marker(folder, &op.id).await?
    } else {
        None
    };
    let mut created = match existing {
        Some(found) => found,
        None => provider.create_contact(folder, &fields, &op.id).await?,
    };
    let local = db::get_contact(db, account_id, &op.target_id).await?;
    if created.folder_id.is_empty() {
        created.folder_id = folder
            .map(str::to_owned)
            .or_else(|| local.as_ref().map(|c| c.folder_id.clone()))
            .unwrap_or_default();
    }

    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    db::delete_contact(&mut tx, account_id, &op.target_id).await?;
    db::retarget_ops(&mut tx, account_id, &op.target_id, &created.id).await?;
    // Ein Kontakt im Standardordner, dessen ID bisher fehlte, verrät sie.
    if folder.is_none()
        && !created.folder_id.is_empty()
        && !db::contact_folder_exists(&mut tx, account_id, &created.folder_id).await?
    {
        let default = ContactFolder {
            id: created.folder_id.clone(),
            is_default: true,
            ..ContactFolder::default()
        };
        db::upsert_contact_folder(&mut tx, account_id, &default, 0).await?;
    }
    if !db::has_pending_op(&mut tx, account_id, &created.id).await? {
        db::upsert_contact(&mut tx, account_id, &created).await?;
    } else {
        // Spätere Änderungen warten noch; bis dahin gilt die lokale Fassung
        // unter der neuen ID.
        let mut kept = local.unwrap_or_else(|| fields.to_contact(&created.id, &created.folder_id));
        kept.id = created.id.clone();
        kept.folder_id = created.folder_id.clone();
        db::upsert_contact(&mut tx, account_id, &kept).await?;
    }
    tx.commit().await?;
    Ok(created.id)
}

/// Verwirft eine wartende oder abgelehnte Änderung an einem Kontakt. Ein
/// neuer Kontakt verschwindet samt allen Änderungen an ihm; sonst wird der
/// Kontakt beim Anbieter neu geholt, damit lokal wieder sein Stand gilt. Ist
/// der Anbieter nicht erreichbar, bleibt die Änderung stehen.
/// `false`, wenn es die Änderung nicht (mehr) gibt.
pub async fn discard<P: ContactsProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op_id: &str,
) -> Result<bool, SyncError> {
    let Some(op) = db::get_pending_op(db, account_id, op_id).await? else {
        return Ok(false);
    };
    let PendingChange::Contact(contact_op) = &op.op else {
        return Ok(false);
    };
    let target = op.target_id.as_str();
    if matches!(contact_op, ContactOp::Create { .. }) {
        let mut tx = db::begin_write(db).await?;
        db::delete_contact(&mut tx, account_id, target).await?;
        db::delete_ops_for_target(&mut tx, account_id, target).await?;
        tx.commit().await?;
        return Ok(true);
    }
    // Ein neuer Kontakt, dessen Anlegen noch unterwegs ist, kommt mit ihm.
    if target.starts_with(LOCAL_PREFIX) {
        let mut tx = db::begin_write(db).await?;
        db::delete_op(&mut tx, account_id, &op.id).await?;
        tx.commit().await?;
        return Ok(true);
    }

    let stored_folder = db::get_contact(db, account_id, target)
        .await?
        .map(|c| c.folder_id);
    let current = with_retry(|| provider.get_contact(target)).await?;
    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    if !db::has_pending_op(&mut tx, account_id, target).await? {
        match current {
            Some(mut contact) => {
                if contact.folder_id.is_empty() {
                    contact.folder_id = stored_folder.unwrap_or_default();
                }
                db::upsert_contact(&mut tx, account_id, &contact).await?;
            }
            None => db::delete_contact(&mut tx, account_id, target).await?,
        }
    }
    tx.commit().await?;
    Ok(true)
}
