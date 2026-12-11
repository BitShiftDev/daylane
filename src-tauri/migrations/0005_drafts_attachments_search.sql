-- Entwürfe: Eine Mail in der Outbox kann auch ein Entwurf sein (status 'draft').
-- Sie wird lokal gespeichert und im Hintergrund als Entwurf beim Anbieter
-- angelegt bzw. aktualisiert, aber erst nach „Senden“ verschickt.
-- `revision` zählt jede lokale Änderung; `uploaded_revision` ist der Stand,
-- den der Anbieter zuletzt bekommen hat. So überschreibt ein langsamer
-- Upload keine neuere Änderung.
ALTER TABLE outbox ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE outbox ADD COLUMN uploaded_revision INTEGER NOT NULL DEFAULT -1;
ALTER TABLE outbox ADD COLUMN updated_at TEXT NOT NULL DEFAULT '';
UPDATE outbox SET updated_at = created_at;

-- Anhänge einer ausgehenden Mail oder eines Entwurfs. Der Inhalt liegt in der
-- Datenbank, damit er mit der Mail verschwindet und Abmelden ihn löscht.
-- `remote_id` ist der Anhang am Entwurf beim Anbieter, sobald hochgeladen.
-- `upload_attempted` heißt: ein Upload wurde angestoßen, sein Ausgang ist offen.
-- `removed` markiert Anhänge, die noch beim Anbieter gelöscht werden müssen.
CREATE TABLE outbox_attachment (
    account_id   TEXT NOT NULL,
    outbox_id    TEXT NOT NULL,
    id           TEXT NOT NULL,
    name         TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size         INTEGER NOT NULL,
    content      BLOB NOT NULL,
    remote_id    TEXT,
    upload_attempted INTEGER NOT NULL DEFAULT 0,
    removed      INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (account_id, outbox_id, id),
    FOREIGN KEY (account_id, outbox_id) REFERENCES outbox (account_id, id) ON DELETE CASCADE
);

-- Reiner Text des Mailtexts für die Suche; füllt der Rust-Kern beim Speichern.
ALTER TABLE message_body ADD COLUMN search_text TEXT;

-- Volltextsuche über Betreff, Absender, Empfänger, Vorschau und (falls
-- gespeichert) Text. rowid ist die rowid der Mail in `message`.
CREATE VIRTUAL TABLE message_search USING fts5(
    subject, sender, recipients, preview, body,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER message_search_insert AFTER INSERT ON message BEGIN
    INSERT INTO message_search (rowid, subject, sender, recipients, preview, body)
    VALUES (
        new.rowid,
        new.subject,
        concat_ws(' ', new.from_name, new.from_address),
        (SELECT group_concat(concat_ws(' ', json_extract(r.value, '$.name'),
                                            json_extract(r.value, '$.address')), ' ')
         FROM json_each(json_array(json(coalesce(new.to_recipients, '[]')),
                                   json(coalesce(new.cc_recipients, '[]')))) l,
              json_each(l.value) r),
        new.body_preview,
        (SELECT search_text FROM message_body
         WHERE account_id = new.account_id AND message_id = new.id)
    );
END;

CREATE TRIGGER message_search_update AFTER UPDATE ON message BEGIN
    DELETE FROM message_search WHERE rowid = old.rowid;
    INSERT INTO message_search (rowid, subject, sender, recipients, preview, body)
    VALUES (
        new.rowid,
        new.subject,
        concat_ws(' ', new.from_name, new.from_address),
        (SELECT group_concat(concat_ws(' ', json_extract(r.value, '$.name'),
                                            json_extract(r.value, '$.address')), ' ')
         FROM json_each(json_array(json(coalesce(new.to_recipients, '[]')),
                                   json(coalesce(new.cc_recipients, '[]')))) l,
              json_each(l.value) r),
        new.body_preview,
        (SELECT search_text FROM message_body
         WHERE account_id = new.account_id AND message_id = new.id)
    );
END;

CREATE TRIGGER message_search_delete AFTER DELETE ON message BEGIN
    DELETE FROM message_search WHERE rowid = old.rowid;
END;

CREATE TRIGGER message_body_search_upsert AFTER INSERT ON message_body BEGIN
    UPDATE message_search SET body = new.search_text
    WHERE rowid = (SELECT rowid FROM message
                   WHERE account_id = new.account_id AND id = new.message_id);
END;

CREATE TRIGGER message_body_search_update AFTER UPDATE OF search_text ON message_body BEGIN
    UPDATE message_search SET body = new.search_text
    WHERE rowid = (SELECT rowid FROM message
                   WHERE account_id = new.account_id AND id = new.message_id);
END;

CREATE TRIGGER message_body_search_delete AFTER DELETE ON message_body BEGIN
    UPDATE message_search SET body = NULL
    WHERE rowid = (SELECT rowid FROM message
                   WHERE account_id = old.account_id AND id = old.message_id);
END;

-- Vorhandene Mails aufnehmen; die Texte folgen, sobald der Rust-Kern
-- `search_text` für schon gespeicherte Texte nachträgt.
INSERT INTO message_search (rowid, subject, sender, recipients, preview, body)
SELECT m.rowid, m.subject, concat_ws(' ', m.from_name, m.from_address),
       (SELECT group_concat(concat_ws(' ', json_extract(r.value, '$.name'),
                                           json_extract(r.value, '$.address')), ' ')
        FROM json_each(json_array(json(coalesce(m.to_recipients, '[]')),
                                  json(coalesce(m.cc_recipients, '[]')))) l,
             json_each(l.value) r),
       m.body_preview, NULL
FROM message m;
