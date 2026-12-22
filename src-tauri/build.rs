fn main() {
    // Linux und andere freie Unix-Desktops: Benachrichtigungen über D-Bus
    // (`notify/desktop.rs`), passend zu den Abhängigkeiten in `Cargo.toml`.
    println!("cargo::rustc-check-cfg=cfg(desktop_notifications)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let unix = std::env::var_os("CARGO_CFG_UNIX").is_some();
    if unix && !matches!(os.as_str(), "macos" | "ios" | "android") {
        println!("cargo::rustc-cfg=desktop_notifications");
    }

    // Eigene Kommandos bekommen Berechtigungen (`allow-<kommando>`), damit die
    // Capabilities festlegen können, welche die Oberfläche aufrufen darf.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "auth_status",
            "sign_in",
            "cancel_sign_in",
            "sign_out",
            "sync_mail",
            "sync_folder",
            "mail_folders",
            "folder_messages",
            "folder_conversations",
            "conversation_messages",
            "message_detail",
            "open_link",
            "queue_mail",
            "outbox_items",
            "retry_outbox_item",
            "discard_outbox_item",
            "save_draft",
            "drafts",
            "open_draft",
            "adopt_draft",
            "add_attachment",
            "remove_attachment",
            "message_attachments",
            "save_attachment",
            "open_saved_file",
            "search_messages",
            "sync_calendar",
            "calendars",
            "calendar_events",
            "event_detail",
            "create_event",
            "update_event",
            "delete_event",
            "respond_to_event",
            "calendar_changes",
            "retry_calendar_change",
            "discard_calendar_change",
            "apply_mail_action",
            "mail_changes",
            "retry_mail_change",
            "discard_mail_change",
            "arrived_state",
            "set_sender_group",
            "set_done_folder",
            "mail_plans",
            "plan_mail",
            "unplan_mail",
            "mail_rules",
            "save_mail_rule",
            "delete_mail_rule",
            "enable_mail_rule",
            "order_mail_rules",
            "preview_mail_rule",
            "sync_contacts",
            "contact_folders",
            "contacts",
            "contact_detail",
            "create_contact",
            "update_contact",
            "delete_contact",
            "contact_changes",
            "retry_contact_change",
            "discard_contact_change",
            "person_history",
            "suggest_recipients",
            "suggest_people",
            "settings",
            "update_settings",
            "quit",
        ]),
    ))
    .expect("Tauri-Build");
}
