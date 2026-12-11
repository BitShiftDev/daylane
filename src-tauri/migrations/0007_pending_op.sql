-- Allgemeine Outbox für eigene Änderungen außer Mails: zuerst Termine, später
-- Kontakte und Mail-Aktionen. Eine Änderung wirkt sofort lokal und wartet
-- hier, bis der Anbieter sie angenommen hat. Abgearbeitet wird nach `seq`,
-- damit Anlegen, Ändern und Löschen desselben Eintrags in Reihenfolge bleiben.
CREATE TABLE pending_op (
    account_id      TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id              TEXT NOT NULL,     -- lokale ID; bei neuen Terminen auch transactionId
    seq             INTEGER NOT NULL,  -- Reihenfolge der Änderungen
    entity          TEXT NOT NULL,     -- 'event'
    kind            TEXT NOT NULL,     -- 'create', 'update', 'delete' oder 'respond'
    target_id       TEXT NOT NULL,     -- Eintrag beim Anbieter; bei neuen 'local:<id>'
    calendar_id     TEXT,              -- Kalender, der danach abgeglichen wird
    label           TEXT NOT NULL,     -- Betreff für die Anzeige
    payload         TEXT NOT NULL,     -- JSON der Änderung (`EventOp`)
    started         INTEGER NOT NULL DEFAULT 0,  -- schon an den Anbieter geschickt
    status          TEXT NOT NULL DEFAULT 'queued',  -- 'queued' oder 'failed'
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_error      TEXT,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (account_id, id)
);

CREATE INDEX pending_op_by_target ON pending_op (account_id, target_id);
CREATE INDEX pending_op_due ON pending_op (account_id, status, seq);
