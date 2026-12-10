-- Ausgehende Mails. Eine Mail liegt hier, bis der Anbieter sie angenommen hat;
-- jeder Schritt dorthin wird gespeichert, damit ein Abbruch (offline, App
-- beendet) beim nächsten Versuch an derselben Stelle weitergeht.
CREATE TABLE outbox (
    account_id        TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id                TEXT NOT NULL,  -- lokale ID, zugleich Markierung am Entwurf
    kind              TEXT NOT NULL,  -- 'new', 'reply', 'replyAll' oder 'forward'
    source_message_id TEXT,           -- Bezugsmail bei Antworten und Weiterleitungen
    subject           TEXT NOT NULL,
    to_recipients     TEXT NOT NULL,  -- JSON-Array aus {name, address}
    cc_recipients     TEXT NOT NULL,
    bcc_recipients    TEXT NOT NULL,
    body_html         TEXT NOT NULL,  -- eigener Text aus dem Editor, ohne Zitat
    quoted_html       TEXT,           -- Text des Entwurfs, wie ihn der Anbieter angelegt hat
    remote_draft_id   TEXT,           -- Entwurf beim Anbieter, sobald angelegt
    send_attempted    INTEGER NOT NULL DEFAULT 0,  -- Senden wurde angestoßen, Ausgang offen
    status            TEXT NOT NULL DEFAULT 'queued',  -- 'queued' oder 'failed'
    attempts          INTEGER NOT NULL DEFAULT 0,
    next_attempt_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_error        TEXT,
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (account_id, id)
);

CREATE INDEX outbox_due ON outbox (account_id, status, next_attempt_at);
