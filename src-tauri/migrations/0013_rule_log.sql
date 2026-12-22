-- Läufe der Regeln über vorhandene Mails („Vorhandene Mails aufräumen“).
CREATE TABLE rule_run (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id         TEXT NOT NULL,
    at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    rule_name  TEXT,           -- NULL: alle aktiven Regeln
    folder_id  TEXT NOT NULL,  -- Ordner, der aufgeräumt wurde
    PRIMARY KEY (account_id, id)
);

-- Was Regeln an Mails geändert haben, ein Eintrag je Mail und Lauf. Einträge
-- verschwinden mit ihrer Mail und nach einer Frist (`db::prune_rule_log`).
CREATE TABLE rule_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id  TEXT NOT NULL,
    message_id  TEXT NOT NULL,
    run_id      TEXT,              -- NULL: beim Eintreffen sortiert
    at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    steps       TEXT NOT NULL,     -- JSON: welche Regel was tat und warum, siehe rules.rs
    from_folder TEXT NOT NULL,
    to_folder   TEXT,              -- NULL: nicht verschoben
    marked_read INTEGER NOT NULL,
    flagged     INTEGER NOT NULL,
    undone_at   TEXT,
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE,
    FOREIGN KEY (account_id, run_id) REFERENCES rule_run (account_id, id) ON DELETE CASCADE
);

CREATE INDEX rule_log_by_message ON rule_log (account_id, message_id);
CREATE INDEX rule_log_by_run ON rule_log (account_id, run_id, at);
