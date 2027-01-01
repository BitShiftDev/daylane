//! Druckt fertige HTML-Dokumente mit WebKitGTK, auf Papier oder als PDF.
//!
//! Gedruckt wird aus einer eigenen, unsichtbaren WebView und nicht aus dem
//! Fenster der App: So steht auf dem Papier nur die Mail, und `window.print()`
//! müsste zudem durch das abgeschottete iframe der Mail hindurch. Die WebView
//! führt keine Skripte aus, folgt keinen Links und behält nichts.
//!
//! Sie steckt in einem Fenster, das GTK nur im Speicher zeichnet. Ohne Fenster
//! hätte sie keine Breite, und Mails mit Regeln für schmale Bildschirme kämen in
//! der Fassung für das Handy aufs Papier.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use tokio::sync::oneshot;
use webkit2gtk::{
    LoadEvent, NavigationPolicyDecision, PolicyDecisionExt, PolicyDecisionType, PrintError,
    PrintOperation, PrintOperationExt, PrintOperationResponse, SettingsExt, WebContext, WebView,
    WebViewExt,
};

use crate::texts;

/// So lange dürfen Bilder laden; danach druckt Daylane, was da ist.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
const MARGIN_MM: f64 = 15.0;
/// Nutzbare Fläche auf A4 bei diesem Rand, in CSS-Pixeln; die Breite wie in `mail-print.ts`.
const PAGE_WIDTH: i32 = 680;
const PAGE_HEIGHT: i32 = 1009;
/// Druckt GTK in eine Datei, heißt der „Drucker“ so, übersetzt in die Sprache des Systems.
const FILE_PRINTER: &str = "Print to File";
const GTK_DOMAIN: &str = "gtk30";

/// Wohin gedruckt wird.
pub enum Target {
    /// Der Druckdialog des Systems über diesem Fenster.
    Dialog(gtk::ApplicationWindow),
    /// Ohne Rückfrage als PDF in diese Datei; Adresse als `file:`-URI.
    Pdf(String),
}

impl Target {
    pub fn pdf(path: &Path) -> Result<Self, String> {
        glib::filename_to_uri(path, None)
            .map(|uri| Self::Pdf(uri.into()))
            .map_err(|e| e.to_string())
    }
}

/// `Ok(false)`, wenn jemand den Druckdialog abgebrochen hat.
pub type Outcome = Result<bool, String>;

/// Ein laufender Druck. Er hält sich über `JOBS` selbst am Leben, bis das
/// Ergebnis feststeht; die Signale kennen ihn nur schwach.
struct Job {
    view: WebView,
    /// Gibt der WebView ihre Größe und ist nie zu sehen.
    window: gtk::OffscreenWindow,
    target: Target,
    started: Cell<bool>,
    operation: RefCell<Option<PrintOperation>>,
    reply: RefCell<Option<oneshot::Sender<Outcome>>>,
}

thread_local! {
    static JOBS: RefCell<Vec<Rc<Job>>> = const { RefCell::new(Vec::new()) };
}

/// Lädt `html` und druckt es. Nur auf dem Hauptthread aufrufen.
pub fn start(html: &str, target: Target, reply: oneshot::Sender<Outcome>) {
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_javascript(false);
    settings.set_enable_javascript_markup(false);
    let view = WebView::builder()
        .web_context(&WebContext::new_ephemeral())
        .settings(&settings)
        .build();
    let window = gtk::OffscreenWindow::builder()
        .default_width(PAGE_WIDTH)
        .default_height(PAGE_HEIGHT)
        .child(&view)
        .build();
    window.show_all();
    let job = Rc::new(Job {
        view: view.clone(),
        window,
        target,
        started: Cell::new(false),
        operation: RefCell::new(None),
        reply: RefCell::new(Some(reply)),
    });
    JOBS.with_borrow_mut(|jobs| jobs.push(job.clone()));

    view.connect_decide_policy(|_, decision, kind| {
        let initial = kind == PolicyDecisionType::NavigationAction
            && decision
                .downcast_ref::<NavigationPolicyDecision>()
                .is_some_and(is_own_document);
        if kind == PolicyDecisionType::Response || initial {
            return false;
        }
        decision.ignore();
        true
    });
    let weak = Rc::downgrade(&job);
    view.connect_load_changed(move |_, event| {
        if event == LoadEvent::Finished
            && let Some(job) = weak.upgrade()
        {
            job.print_soon();
        }
    });
    let weak = Rc::downgrade(&job);
    view.connect_web_process_terminated(move |_, _| {
        if let Some(job) = weak.upgrade() {
            job.finish(Err(texts::common::print_view_crashed().into()));
        }
    });
    let weak = Rc::downgrade(&job);
    glib::timeout_add_local_once(LOAD_TIMEOUT, move || {
        if let Some(job) = weak.upgrade() {
            job.print_soon();
        }
    });
    view.load_html(html, None);
}

/// `load_html` lädt ohne Basisadresse als `about:blank`; alles andere wäre ein Link.
fn is_own_document(decision: &NavigationPolicyDecision) -> bool {
    use webkit2gtk::{NavigationPolicyDecisionExt, URIRequestExt};
    decision
        .navigation_action()
        .and_then(|action| action.request())
        .and_then(|request| request.uri())
        .is_some_and(|uri| uri == "about:blank")
}

impl Job {
    /// Druckt beim nächsten Durchlauf der Hauptschleife, nicht mitten in einem Signal von WebKit.
    fn print_soon(self: Rc<Self>) {
        if self.started.replace(true) {
            return;
        }
        glib::idle_add_local_once(move || self.print());
    }

    fn print(self: Rc<Self>) {
        let operation = PrintOperation::new(&self.view);
        let page = gtk::PageSetup::new();
        page.set_top_margin(MARGIN_MM, gtk::Unit::Mm);
        page.set_right_margin(MARGIN_MM, gtk::Unit::Mm);
        page.set_bottom_margin(MARGIN_MM, gtk::Unit::Mm);
        page.set_left_margin(MARGIN_MM, gtk::Unit::Mm);
        operation.set_page_setup(&page);

        let weak = Rc::downgrade(&self);
        operation.connect_failed(move |_, error| {
            // Auch ein Abbruch im Dialog des Druckers meldet sich hier.
            let cancelled = error.matches(gtk::PrintError::General) && error.message().is_empty();
            if let Some(job) = weak.upgrade() {
                job.finish(if cancelled {
                    Ok(false)
                } else {
                    Err(describe(error))
                });
            }
        });
        let weak = Rc::downgrade(&self);
        operation.connect_finished(move |_| {
            if let Some(job) = weak.upgrade() {
                job.finish(Ok(true));
            }
        });
        self.operation.replace(Some(operation.clone()));

        match &self.target {
            Target::Dialog(window) => {
                if operation.run_dialog(Some(window)) == PrintOperationResponse::Cancel {
                    self.finish(Ok(false));
                }
            }
            Target::Pdf(uri) => {
                let settings = gtk::PrintSettings::new();
                settings.set_printer(&glib::dgettext(Some(GTK_DOMAIN), FILE_PRINTER));
                settings.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
                settings.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(uri));
                operation.set_print_settings(&settings);
                operation.print();
            }
        }
    }

    fn finish(self: Rc<Self>, outcome: Outcome) {
        let Some(reply) = self.reply.take() else {
            return;
        };
        // Wer gefragt hat, kann inzwischen weg sein, etwa nach dem Neuladen der Oberfläche.
        let _ = reply.send(outcome);
        // WebView und Auftrag erst freigeben, wenn ihr eigenes Signal vorbei ist.
        glib::idle_add_local_once(move || {
            self.operation.take();
            // GTK hält jedes Fenster selbst fest, bis es geschlossen ist.
            self.window.close();
            JOBS.with_borrow_mut(|jobs| jobs.retain(|job| !Rc::ptr_eq(job, &self)));
        });
    }
}

fn describe(error: &glib::Error) -> String {
    if error.matches(PrintError::PrinterNotFound) {
        texts::common::no_printer().into()
    } else {
        error.message().to_owned()
    }
}
