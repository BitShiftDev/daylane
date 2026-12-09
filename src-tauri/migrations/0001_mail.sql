-- Konten. Version 1.0 nutzt genau eins; account_id in allen Tabellen hält
-- den Weg zu mehreren Konten offen, ohne spätere Umbauten.
CREATE TABLE account (
    id           TEXT PRIMARY KEY NOT NULL,  -- Benutzer-ID beim Anbieter
    email        TEXT NOT NULL,
    display_name TEXT
);

-- Mailordner, flach gespeichert; die Hierarchie ergibt sich aus parent_id.
-- Inhaltsspalten sind nullable, weil Delta-Antworten bei Änderungen nur
-- einen Teil der Felder liefern dürfen (siehe Upsert mit COALESCE).
CREATE TABLE mail_folder (
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id           TEXT NOT NULL,
    parent_id    TEXT,
    display_name TEXT,
    is_hidden    INTEGER,
    child_count  INTEGER,
    total_count  INTEGER,
    unread_count INTEGER,
    PRIMARY KEY (account_id, id)
);

-- Mails ohne Inhalt; der Text wird später bei Bedarf nachgeladen.
-- Kein Fremdschlüssel auf mail_folder: Ordner und Mails werden unabhängig
-- abgeglichen, die Reihenfolge ist nicht garantiert.
CREATE TABLE message (
    account_id          TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id                  TEXT NOT NULL,
    folder_id           TEXT NOT NULL,
    conversation_id     TEXT,
    internet_message_id TEXT,
    subject             TEXT,
    body_preview        TEXT,
    from_name           TEXT,
    from_address        TEXT,
    to_recipients       TEXT,  -- JSON-Array aus {name, address}
    cc_recipients       TEXT,  -- JSON-Array aus {name, address}
    received_at         TEXT,  -- ISO 8601 in UTC, wie vom Anbieter geliefert
    sent_at             TEXT,
    is_read             INTEGER,
    is_draft            INTEGER,
    has_attachments     INTEGER,
    importance          TEXT,
    flag_status         TEXT,
    categories          TEXT,  -- JSON-Array aus Zeichenketten
    PRIMARY KEY (account_id, id)
);

CREATE INDEX message_by_folder ON message (account_id, folder_id, received_at DESC);
CREATE INDEX message_by_conversation ON message (account_id, conversation_id, received_at);

-- Delta-Link je abgeglichenem Bestand, unverändert wiederzuverwenden.
-- resource ist 'mail_folders' oder 'messages:<Ordner-ID>'.
CREATE TABLE sync_state (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    resource   TEXT NOT NULL,
    delta_link TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (account_id, resource)
);
