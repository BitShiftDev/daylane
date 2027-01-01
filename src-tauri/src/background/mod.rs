//! Was ohne Zutun der Oberfläche läuft: der Abruf je Konto, das Senden aus den
//! Outboxen, Läufe der Regeln und Meldungen. Die Kommandos stoßen davon nur
//! Teile an.

pub mod calendar;
pub mod contacts;
pub mod mail;
pub mod notifications;
pub mod older_mail;
pub mod pending;
pub mod rule_jobs;
pub mod send_later;

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::accounts::AccountState;
use crate::accounts::mailbox::NO_ACCESS_WAIT;
use crate::app_state::AppState;
use crate::db;
use crate::error::ErrorKind;
use calendar::emit_sync;
use contacts::sync_contacts_if_due;
use mail::{MAIL_SYNC_FAILED_EVENT, MAIL_SYNCED_EVENT, process_outbox_briefly, spawn_prefetch};
use older_mail::load_older_mail;
use pending::process_pending_changes;
use send_later::send_scheduled;

// ---------- Ereignisse ----------

/// Inhalt eines Ereignisses zu einem Postfach: die Angaben selbst, dazu das Konto.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountEvent<'a, T> {
    pub(crate) account_id: &'a str,
    #[serde(flatten)]
    pub(crate) content: T,
}

/// Meldet der Oberfläche etwas zu einem Konto. Schlägt das fehl, gibt es kein
/// Fenster mehr; alles andere läuft weiter.
pub(crate) fn emit_for(
    app: &AppHandle,
    account: &AccountState,
    event: &str,
    content: impl Serialize + Clone,
) {
    let _ = app.emit(
        event,
        AccountEvent {
            account_id: account.id(),
            content,
        },
    );
}

// ---------- Abruf ----------

/// Wer nach dem Start der App oder einer Anmeldung zuerst abruft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirstSync {
    /// Die Oberfläche, denn sie zeigt das Konto gerade, vielleicht neben anderen.
    ByInterface,
    /// Der Hintergrund, kurz nachdem das gezeigte Konto an der Reihe war.
    Soon,
}

impl FirstSync {
    /// Wartezeit bis zum ersten Abruf im Hintergrund; `None`: ein ganzer Abstand.
    pub(crate) fn wait(self) -> Option<Duration> {
        match self {
            FirstSync::ByInterface => None,
            FirstSync::Soon => Some(Duration::from_secs(5)),
        }
    }
}

/// Startet den Abruf und das Senden im Hintergrund für alle Konten; beim Start
/// der App. Später angemeldete beginnen mit ihrer Anmeldung.
pub fn run_accounts(app: &AppHandle) {
    let state = app.state::<AppState>();
    let accounts = state.accounts.all();
    let general = state.settings().general;
    let joint = general.all_accounts.then(|| state.joint_accounts());
    let shown = shown_at_start(&accounts, joint.as_deref(), general.last_account.as_deref());
    for account in &accounts {
        let first = if shown.contains(&account.id()) {
            FirstSync::ByInterface
        } else {
            FirstSync::Soon
        };
        run_in_background(app, account, first);
    }
}

/// Womit die Oberfläche beginnt: mit allen aus `joint`, sofern es mehrere
/// sind, sonst mit dem zuletzt gezeigten Konto oder dem ersten.
pub(crate) fn shown_at_start<'a>(
    accounts: &'a [Arc<AccountState>],
    joint: Option<&'a [Arc<AccountState>]>,
    last: Option<&str>,
) -> Vec<&'a str> {
    if let Some(joint) = joint.filter(|joint| joint.len() > 1) {
        return joint.iter().map(|a| a.id()).collect();
    }
    accounts
        .iter()
        .find(|a| Some(a.id()) == last)
        .or(accounts.first())
        .map(|a| a.id())
        .into_iter()
        .collect()
}

/// Jedes Konto läuft für sich: Ist eins offline oder seine Anmeldung
/// abgelaufen, geht es bei den anderen weiter.
pub(crate) fn run_in_background(app: &AppHandle, account: &Arc<AccountState>, first: FirstSync) {
    tauri::async_runtime::spawn(auto_sync(app.clone(), account.clone(), first));
    tauri::async_runtime::spawn(send_scheduled(app.clone(), account.clone()));
    tauri::async_runtime::spawn(load_older_mail(app.clone(), account.clone()));
}

/// Fragt für ein Konto in regelmäßigen Abständen Posteingang, gesendete
/// Elemente und den Standardkalender ab (weitere Kalender und Kontakte seltener)
/// und schickt eigene Mails sowie Änderungen an Mails und Terminen, bis es
/// abgemeldet wird, und meldet die Ergebnisse der Oberfläche als Ereignisse.
///
/// Ohne eigenen Server gibt es keine Push-Nachrichten von Graph, deshalb wird
/// gefragt; den Abstand bestimmen die Einstellungen. Ändert er sich, beginnt
/// die Wartezeit mit dem neuen Abstand von vorn. Bringt erst der Abgleich eine gesendete
/// Mail, beginnt er gleich nach dem Senden. Den ersten Abruf des Kontos,
/// das die Oberfläche zeigt, übernimmt sie; die übrigen beginnen kurz danach.
/// Kalender und Kontakte nur, wenn das Konto sie hat.
async fn auto_sync(app: AppHandle, account: Arc<AccountState>, first: FirstSync) {
    let state = app.state::<AppState>();
    let mut settings_changed = state.settings_changed.subscribe();
    let mut first_wait = first.wait();
    let mut no_access = false;
    loop {
        let mut interval = state.settings().sync_interval();
        if no_access {
            interval = interval.max(NO_ACCESS_WAIT);
        }
        tokio::select! {
            () = account.sign_out_signal.raised() => return,
            () = tokio::time::sleep(first_wait.unwrap_or(interval)) => first_wait = None,
            _ = settings_changed.changed() => continue,
            () = account.sync_soon.notified() => {}
        }
        process_outbox_briefly(&app, &account).await;
        // Eigene Änderungen an Mails und Terminen zuerst, damit der Abgleich sie mitbringt.
        let changed = process_pending_changes(&app, &account).await;
        let synced = account.sync_mail_now().await;
        no_access = matches!(&synced, Err(e) if e.kind == ErrorKind::NoAccess);
        match synced {
            Ok(sync) => {
                sync.finish(&app, &account).await;
                spawn_prefetch(account.clone());
                emit_for(&app, &account, MAIL_SYNCED_EVENT, sync.summary);
            }
            // Währenddessen abgemeldet: nichts zu melden.
            Err(e) if e.kind == ErrorKind::SignedOut => return,
            Err(e) => emit_for(&app, &account, MAIL_SYNC_FAILED_EVENT, e),
        }
        // Erst jetzt fragen: Den lokalen Kalender schaltet jemand im Betrieb ein und aus.
        let capabilities = account.capabilities();
        if capabilities.calendar {
            let calendar = account.sync_calendar_now(false, &changed).await;
            emit_sync(&app, &account, calendar);
        }
        if capabilities.contacts {
            sync_contacts_if_due(&app, &account).await;
        }
    }
}

/// Ergänzt beim Start den Suchtext für Mailtexte, die vor der Volltextsuche
/// gespeichert wurden. Schlägt das fehl, fehlen nur diese Texte in der Suche.
pub async fn backfill_search(app: AppHandle) {
    let _ = db::backfill_search_text(&app.state::<AppState>().db).await;
}
