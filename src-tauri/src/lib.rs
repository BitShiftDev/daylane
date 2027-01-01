pub mod accounts;
pub mod app_state;
pub mod auth;
pub mod background;
pub mod civil;
#[cfg(test)]
mod command_lists;
pub mod commands;
pub mod compose;
pub mod db;
pub mod error;
pub mod google;
pub mod graph;
pub mod imap;
pub mod inline;
pub mod language;
pub mod local_calendar;
mod mail_header;
pub mod mail_servers;
mod mail_structure;
pub mod meeting;
pub mod model;
pub mod notify;
#[cfg(target_os = "linux")]
pub mod print;
pub mod provider;
pub mod rule_file;
pub mod rules;
pub mod senders;
pub mod settings;
pub mod smtp;
pub mod sync;
pub mod text;
pub mod texts;
pub mod window;

use tauri::Manager;

/// Friert `Object.prototype` in der Oberfläche ein, bevor deren Code läuft.
/// Statt `freezePrototype` von Tauri, weil FullCalendar damit nicht startet.
fn freeze_prototype<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("freeze-prototype")
        .js_init_script(include_str!("../scripts/freeze-prototype.js"))
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Als Erstes: Ein zweiter Start holt nur das laufende Fenster nach vorn.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_window(app, None);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(freeze_prototype())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            // Datenbank samt WAL-Dateien nur für den Benutzer lesbar.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            }
            let config_dir = app.path().app_config_dir()?;
            // Ohne Schlüsselbund kein Schlüssel für die Datenbank: dann startet die App nicht.
            // check:texts aus: Der Grund für den gescheiterten Start steht nur in der Konsole.
            let store = auth::KeyringStore::init()
                .map_err(|e| format!("Schlüsselbund nicht erreichbar: {e}"))?;
            // check:texts aus: ebenso
            let (key, key_is_new) = db::crypt::load_or_create_key(&store)
                .map_err(|e| format!("Schlüssel der Datenbank: {e}"))?;
            let state = tauri::async_runtime::block_on(async {
                let opened = db::open(&dir.join("daylane.sqlite"), &key, key_is_new).await?;
                Ok::<_, Box<dyn std::error::Error>>(
                    app_state::AppState::load(opened, config_dir).await?,
                )
            })?;
            app.manage(state);
            commands::apply_locale_to_fields(app.handle());
            app.manage(window::notifier(app.handle()));
            tauri::async_runtime::spawn(background::backfill_search(app.handle().clone()));
            background::run_accounts(app.handle());
            tauri::async_runtime::spawn(background::notifications::remind(app.handle().clone()));
            Ok(())
        })
        .on_window_event(window::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::auth_status,
            commands::sign_in,
            commands::cancel_sign_in,
            commands::sign_out,
            commands::find_mail_server,
            commands::add_mail_account,
            commands::renew_mail_password,
            commands::allow_shared_mailboxes,
            commands::add_shared_mailbox,
            commands::set_mailbox_options,
            commands::set_local_calendar,
            commands::auto_reply,
            commands::save_auto_reply,
            commands::allow_auto_reply,
            commands::sync_mail,
            commands::sync_folder,
            commands::mail_folders,
            commands::mail_labels,
            commands::create_mail_folder,
            commands::rename_mail_folder,
            commands::trash_mail_folder,
            commands::restore_mail_folder,
            commands::delete_mail_folder,
            commands::print_mail,
            commands::save_mail_pdf,
            commands::folder_messages,
            commands::folder_conversations,
            commands::label_messages,
            commands::label_conversations,
            commands::create_mail_label,
            commands::change_mail_label,
            commands::mail_label_loss,
            commands::delete_mail_label,
            commands::joint_messages,
            commands::joint_conversations,
            commands::conversation_messages,
            commands::message_detail,
            commands::open_link,
            commands::queue_mail,
            commands::outbox_items,
            commands::retry_outbox_item,
            commands::confirm_outbox_item,
            commands::discard_outbox_item,
            commands::recall_outbox_item,
            commands::save_draft,
            commands::drafts,
            commands::open_draft,
            commands::adopt_draft,
            commands::change_draft_sender,
            commands::add_attachment,
            commands::remove_attachment,
            commands::message_attachments,
            commands::message_inline_images,
            commands::draft_inline_images,
            commands::save_attachment,
            commands::open_saved_file,
            commands::search_messages,
            commands::sync_calendar,
            commands::calendars,
            commands::calendar_events,
            commands::event_detail,
            commands::attendee_times,
            commands::create_event,
            commands::update_event,
            commands::delete_event,
            commands::respond_to_event,
            commands::apply_mail_action,
            commands::pending_changes,
            commands::retry_pending_change,
            commands::discard_pending_change,
            commands::arrived_state,
            commands::set_sender_group,
            commands::set_done_folder,
            commands::mail_plans,
            commands::plan_mail,
            commands::unplan_mail,
            commands::mail_rules,
            commands::save_mail_rule,
            commands::delete_mail_rule,
            commands::enable_mail_rule,
            commands::order_mail_rules,
            commands::preview_mail_rule,
            commands::used_categories,
            commands::sender_folder,
            commands::rule_suggestion,
            commands::decline_rule_suggestion,
            commands::export_mail_rules,
            commands::read_mail_rules,
            commands::import_mail_rules,
            commands::rule_history,
            commands::rule_run_entries,
            commands::message_rule_entry,
            commands::undo_rule_entry,
            commands::preview_rule_run,
            commands::load_rule_texts,
            commands::start_rule_run,
            commands::undo_rule_run,
            commands::rule_job,
            commands::cancel_rule_job,
            commands::sync_contacts,
            commands::contact_folders,
            commands::contacts,
            commands::contact_detail,
            commands::create_contact,
            commands::update_contact,
            commands::delete_contact,
            commands::person_history,
            commands::suggest_recipients,
            commands::suggest_people,
            commands::language,
            commands::settings,
            commands::update_settings,
            commands::quit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
