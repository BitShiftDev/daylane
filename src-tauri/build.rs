fn main() {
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
        ]),
    ))
    .expect("Tauri-Build");
}
