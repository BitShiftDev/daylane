//! Ordner anlegen, umbenennen, verschieben und löschen.
//!
//! Auf dem Server steckt die Hierarchie im Namen: „Garten“ unter „Projekte“ heißt
//! `Projekte/Garten`, Verschieben ist also Umbenennen. Vor jeder Änderung holt Daylane die
//! Ordnerliste, denn nur sie nennt das Trennzeichen und zeigt, was es gerade gibt.

use std::collections::HashMap;

use super::folders::{self, INBOX_NAME, Listed, ROOT, Shown, stored};
use super::line::Talk;
use super::messages::{self, Purpose};
use super::{Command, ImapError, new_id, utf7};
use crate::db::{self, Db, ImapFolder};
use crate::model::MailFolder;
use crate::provider::ProviderError;
use crate::texts;

/// Alle Ordner, wie sie der Server gerade nennt.
struct Tree {
    folders: Vec<Listed>,
    gmail: bool,
}

impl Tree {
    async fn read(talk: &mut Talk<'_>) -> Result<Self, ImapError> {
        // Mancher Server ändert keinen Ordner, der gerade geöffnet ist.
        messages::open(talk, INBOX_NAME, Purpose::Read).await?;
        let (reply, _) = folders::list(talk).await?;
        Ok(Self {
            folders: folders::read_list(&reply),
            gmail: folders::is_gmail(talk),
        })
    }

    fn has(&self, name: &str) -> bool {
        self.folders.iter().any(|f| f.name == name)
    }

    fn delimiter(&self) -> Option<&str> {
        self.folders.iter().find_map(|f| f.delimiter.as_deref())
    }

    /// Was vor den Namen gehört, damit ein Ordner unter `parent` oder ganz oben steht.
    fn prefix(&self, parent: Option<&str>) -> Result<String, ProviderError> {
        let parent = match parent {
            None if folders::inbox_is_prefix(&self.folders) => Some(INBOX_NAME),
            parent => parent,
        };
        match (parent, self.delimiter()) {
            (None, _) => Ok(String::new()),
            (Some(parent), Some(delimiter)) => Ok(format!("{parent}{delimiter}")),
            (Some(_), None) => Err(ProviderError::Rejected(
                texts::imap::no_subfolders().to_owned(),
            )),
        }
    }

    /// Der Ordner `name` samt allen darunter, die tiefsten zuletzt.
    fn with_below(&self, name: &str) -> Vec<&Listed> {
        let below = self.delimiter().map(|d| format!("{name}{d}"));
        let is_below = |f: &Listed| below.as_ref().is_some_and(|b| f.name.starts_with(b));
        let mut found: Vec<&Listed> = self
            .folders
            .iter()
            .filter(|f| f.name == name || is_below(f))
            .collect();
        found.sort_by_key(|f| f.name.len());
        found
    }

    /// Wie die Oberfläche den Ordner `name` zeigt.
    fn shown(&self, name: &str) -> Option<Shown<'_>> {
        let mut shown = folders::arrange(&self.folders, self.gmail).into_iter();
        shown.find(|f| f.name == name)
    }

    /// Der Ordner `name`, wie ihn auch der nächste Abgleich meldet. `known` sind die, die
    /// schon eine ID haben.
    fn mail_folder(&self, name: &str, id: &str, known: &[ImapFolder]) -> MailFolder {
        let shown = self.shown(name);
        let parent = shown.as_ref().and_then(|f| f.parent);
        let parent = parent.and_then(|name| known.iter().find(|k| k.name == name));
        MailFolder {
            id: id.to_owned(),
            parent_id: Some(parent.map_or(ROOT, |p| &p.id).to_owned()),
            display_name: shown.map(|f| f.label),
            ..MailFolder::default()
        }
    }
}

/// Ein Name, wie ihn der Server für eine Ebene erwartet.
fn level(tree: &Tree, name: &str) -> Result<String, ProviderError> {
    if tree.delimiter().is_some_and(|d| name.contains(d)) {
        // Daraus machte der Server zwei Ebenen.
        return Err(ProviderError::Rejected(
            texts::folders::name_invalid().to_owned(),
        ));
    }
    Ok(utf7::encode(name))
}

fn taken() -> ProviderError {
    ProviderError::Conflict(texts::folders::name_taken().to_owned())
}

/// Viele Programme zeigen nur Ordner, die der Nutzer abonniert hat. Scheitert das, ist die
/// eigentliche Änderung trotzdem gelungen.
async fn subscribe(talk: &mut Talk<'_>, command: &str, name: &str) {
    let _ = talk.ask(Command::new(command).string(name)).await;
}

/// Legt einen Ordner an. `None`, wenn es `parent` auf dem Server nicht mehr gibt.
pub(super) async fn create(
    db: &Db,
    account_id: &str,
    talk: &mut Talk<'_>,
    parent: Option<&ImapFolder>,
    name: &str,
) -> Result<Option<MailFolder>, ProviderError> {
    let mut tree = Tree::read(talk).await?;
    if parent.is_some_and(|p| !tree.has(&p.name)) {
        return Ok(None);
    }
    let name = tree.prefix(parent.map(|p| p.name.as_str()))? + &level(&tree, name)?;
    // Eine Ebene ohne Mails darf noch ein richtiger Ordner werden.
    if tree.folders.iter().any(|f| f.name == name && !f.container) {
        return Err(taken());
    }
    talk.ask(Command::new("CREATE").string(&name)).await?;
    subscribe(talk, "SUBSCRIBE", &name).await;

    tree.folders.retain(|f| f.name != name);
    let created = Listed::new(&name, tree.delimiter(), &[]);
    tree.folders.push(created);
    let known = db::imap_folders(db, account_id).await.map_err(stored)?;
    let before = known.iter().find(|k| k.name == name);
    let folder = ImapFolder {
        id: before.map_or_else(new_id, |k| k.id.clone()),
        role: tree.shown(&name).and_then(|f| f.role).map(str::to_owned),
        name,
        uid_validity: None,
    };
    let created = tree.mail_folder(&folder.name, &folder.id, &known);
    db::store_imap_folders(db, account_id, &[folder], &[])
        .await
        .map_err(stored)?;
    Ok(Some(MailFolder {
        total_count: Some(0),
        unread_count: Some(0),
        ..created
    }))
}

/// Benennt einen Ordner um. `None`, wenn es ihn auf dem Server nicht mehr gibt.
pub(super) async fn rename(
    db: &Db,
    account_id: &str,
    talk: &mut Talk<'_>,
    folder: &ImapFolder,
    name: &str,
) -> Result<Option<MailFolder>, ProviderError> {
    let tree = Tree::read(talk).await?;
    let Some(shown) = tree.shown(&folder.name) else {
        return Ok(None);
    };
    let new = tree.prefix(shown.parent)? + &level(&tree, name)?;
    change_name(db, account_id, talk, tree, folder, &new).await
}

/// Verschiebt einen Ordner unter `parent` oder ganz nach oben. `None`, wenn es einen der
/// beiden auf dem Server nicht mehr gibt.
pub(super) async fn relocate(
    db: &Db,
    account_id: &str,
    talk: &mut Talk<'_>,
    folder: &ImapFolder,
    parent: Option<&ImapFolder>,
) -> Result<Option<MailFolder>, ProviderError> {
    let tree = Tree::read(talk).await?;
    let Some(shown) = tree.shown(&folder.name) else {
        return Ok(None);
    };
    if parent.is_some_and(|p| !tree.has(&p.name)) {
        return Ok(None);
    }
    // Fehlt über ihm eine Ebene, gehört sie zu seinem Namen und kommt mit.
    let own = &folder.name[tree.prefix(shown.parent)?.len()..];
    let new = tree.prefix(parent.map(|p| p.name.as_str()))? + own;
    change_name(db, account_id, talk, tree, folder, &new).await
}

async fn change_name(
    db: &Db,
    account_id: &str,
    talk: &mut Talk<'_>,
    mut tree: Tree,
    folder: &ImapFolder,
    new: &str,
) -> Result<Option<MailFolder>, ProviderError> {
    let known = db::imap_folders(db, account_id).await.map_err(stored)?;
    if folder.name == new {
        return Ok(Some(tree.mail_folder(new, &folder.id, &known)));
    }
    if tree.has(new) {
        return Err(taken());
    }
    // Die Ordner darunter benennt der Server mit um.
    let renamed: HashMap<String, String> = tree
        .with_below(&folder.name)
        .into_iter()
        .map(|f| {
            (
                f.name.clone(),
                new.to_owned() + &f.name[folder.name.len()..],
            )
        })
        .collect();
    let command = Command::new("RENAME").string(&folder.name).string(new);
    talk.ask(command).await?;

    let ids: Vec<(String, String)> = known
        .iter()
        .filter_map(|k| Some((k.id.clone(), renamed.get(&k.name)?.clone())))
        .collect();
    db::rename_imap_folders(db, account_id, &ids)
        .await
        .map_err(stored)?;
    for (old, new) in &renamed {
        subscribe(talk, "SUBSCRIBE", new).await;
        subscribe(talk, "UNSUBSCRIBE", old).await;
    }

    for listed in &mut tree.folders {
        if let Some(new) = renamed.get(&listed.name) {
            listed.name.clone_from(new);
        }
    }
    let known = db::imap_folders(db, account_id).await.map_err(stored)?;
    Ok(Some(tree.mail_folder(new, &folder.id, &known)))
}

/// Löscht einen Ordner samt allen darunter und ihren Mails.
pub(super) async fn delete(talk: &mut Talk<'_>, folder: &ImapFolder) -> Result<(), ProviderError> {
    let tree = Tree::read(talk).await?;
    // Von unten nach oben: Einen Ordner, unter dem noch einer liegt, behält der Server.
    for folder in tree.with_below(&folder.name).into_iter().rev() {
        match talk.ask(Command::new("DELETE").string(&folder.name)).await {
            Ok(_) => {}
            // Eine Ebene ohne Mails verschwindet oft von selbst mit dem letzten Ordner darin.
            Err(ImapError::Refused { code, .. }) if folder.container || code == "NONEXISTENT" => {}
            Err(e) => return Err(e.into()),
        }
        subscribe(talk, "UNSUBSCRIBE", &folder.name).await;
    }
    Ok(())
}
