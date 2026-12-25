//! Eine Mail drucken oder als PDF im Download-Ordner sichern. Das Dokument
//! baut die Oberfläche (`mail/mail-print.ts`) und bereinigt darin die Mail;
//! gedruckt wird es von `crate::print`.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, WebviewWindow};
use tokio::sync::Mutex;

use super::attachments::{SavedFile, clean_file_name, downloads, write_new};
use super::{CommandError, CommandResult, ErrorKind};
use crate::texts;

/// Unterordner im Datenverzeichnis für PDFs, bis sie im Download-Ordner liegen.
const PDF_DIR: &str = "pdf";
const PDF_EXTENSION: &str = ".pdf";

/// Ein Druck nach dem anderen; zwei Druckdialoge zugleich verwirren nur.
static PRINTING: Mutex<()> = Mutex::const_new(());

fn failed(message: impl std::fmt::Display) -> CommandError {
    CommandError::new(
        ErrorKind::Other,
        texts::common::not_printed(&message.to_string()),
    )
}

/// Druckt `html` über den Druckdialog des Systems; `false`, wenn jemand dort abbricht.
#[tauri::command]
pub async fn print_mail(
    app: AppHandle,
    window: WebviewWindow,
    html: String,
) -> CommandResult<bool> {
    let _printing = PRINTING.lock().await;
    run(&app, html, Destination::Dialog(Box::new(window))).await
}

/// Sichert `html` als PDF `name` im Download-Ordner, ohne Vorhandenes zu überschreiben.
#[tauri::command]
pub async fn save_mail_pdf(app: AppHandle, html: String, name: String) -> CommandResult<SavedFile> {
    let _printing = PRINTING.lock().await;
    let name = pdf_name(&name);
    let temp = TempDir::create(app.path().app_data_dir().map_err(failed)?.join(PDF_DIR))
        .map_err(failed)?;
    let file = temp.0.join("mail.pdf");
    run(&app, html, Destination::Pdf(file.clone())).await?;
    let dir = downloads(&app)?;
    let path = tauri::async_runtime::spawn_blocking(move || {
        let content = std::fs::read(&file)?;
        write_new(&dir, &name, &content)
    })
    .await
    .map_err(failed)?
    .map_err(|e| CommandError::new(ErrorKind::Other, texts::common::not_saved(&e.to_string())))?;
    Ok(SavedFile::at(&path))
}

enum Destination {
    /// Druckdialog über diesem Fenster.
    Dialog(Box<WebviewWindow>),
    Pdf(PathBuf),
}

/// Druckt auf dem Hauptthread, wo GTK läuft, und wartet auf das Ergebnis.
#[cfg(target_os = "linux")]
async fn run(app: &AppHandle, html: String, destination: Destination) -> CommandResult<bool> {
    use crate::print::{self, Target};

    let (reply, outcome) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let target = match destination {
            Destination::Dialog(window) => window
                .gtk_window()
                .map(Target::Dialog)
                .map_err(|e| e.to_string()),
            Destination::Pdf(path) => Target::pdf(&path),
        };
        match target {
            Ok(target) => print::start(&html, target, reply),
            Err(e) => {
                let _ = reply.send(Err(e));
            }
        }
    })
    .map_err(failed)?;
    outcome.await.map_err(failed)?.map_err(failed)
}

#[cfg(not(target_os = "linux"))]
async fn run(_: &AppHandle, _: String, destination: Destination) -> CommandResult<bool> {
    let (Destination::Dialog(_) | Destination::Pdf(_)) = destination;
    Err(failed(texts::common::only_on_linux()))
}

/// Dateiname mit genau einer Endung `.pdf`.
fn pdf_name(name: &str) -> String {
    // Ein Schrägstrich im Betreff trennt hier keine Ordner.
    let name = clean_file_name(&name.replace(['/', '\\'], "_"));
    let stem = match name.len().checked_sub(PDF_EXTENSION.len()) {
        Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(PDF_EXTENSION) => {
            &name[..at]
        }
        _ => &name,
    };
    format!("{stem}{PDF_EXTENSION}")
}

/// Leerer Ordner, der mit dem Wert wieder verschwindet. Was ein Absturz
/// zurückließ, räumt der nächste Aufruf weg.
struct TempDir(PathBuf);

impl TempDir {
    fn create(path: PathBuf) -> std::io::Result<Self> {
        remove(&path)?;
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if let Err(e) = remove(&self.0) {
            eprintln!("Daylane: Vorläufiges PDF nicht gelöscht: {e}");
        }
    }
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_names_are_safe_and_end_once() {
        for (given, expected) in [
            ("2026-12-08 Rechnung", "2026-12-08 Rechnung.pdf"),
            ("Rechnung.PDF", "Rechnung.pdf"),
            ("AW: Plan 1/2", "AW_ Plan 1_2.pdf"),
            ("../../etc/passwd", "_.._etc_passwd.pdf"),
            ("Grüße", "Grüße.pdf"),
        ] {
            assert_eq!(pdf_name(given), expected);
        }
        assert!(pdf_name(&"ü".repeat(400)).len() <= 255);
    }

    #[test]
    fn the_temporary_directory_disappears_with_its_content() {
        let path = std::env::temp_dir().join(format!("daylane-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("alt.pdf"), "alt").unwrap();

        let temp = TempDir::create(path.clone()).unwrap();
        assert!(!path.join("alt.pdf").exists());
        std::fs::write(temp.0.join("mail.pdf"), "neu").unwrap();
        drop(temp);

        assert!(!path.exists());
    }
}
