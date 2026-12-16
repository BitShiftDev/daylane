-- Gemeldete Erinnerungen, damit jede nur einmal erscheint. Der Beginn gehört
-- zum Schlüssel: Wird ein Termin verschoben, meldet sich die Erinnerung neu.
-- Kein Fremdschlüssel auf event: Ein Abgleich darf den Termin ersetzen.
CREATE TABLE reminder_notified (
    account_id  TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    event_id    TEXT NOT NULL,
    start_at    TEXT NOT NULL,  -- UTC, wie event.start_at
    notified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (account_id, event_id, start_at)
);
