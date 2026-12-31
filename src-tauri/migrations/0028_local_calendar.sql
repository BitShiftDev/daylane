-- Lokaler Kalender eines IMAP-Kontos: Termine, die es nur auf diesem Rechner gibt.
-- Ausgeschaltet verschwindet er aus der Oberfläche, seine Termine bleiben hier stehen.
ALTER TABLE imap_account ADD COLUMN local_calendar INTEGER NOT NULL DEFAULT 0;

-- Die Termine selbst, Serien als Vorlage. Was davon in Ansichten, Suche und
-- Erinnerungen zu sehen ist, steht wie bei anderen Kalendern in `event` und
-- lässt sich jederzeit neu daraus berechnen.
CREATE TABLE local_event (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id         TEXT NOT NULL,
    fields     TEXT NOT NULL,  -- JSON (`EventFields`), Zeiten als Ortszeit samt Zone
    recurrence TEXT,           -- JSON (`Recurrence`), nur bei Serien
    PRIMARY KEY (account_id, id)
);

-- Einzelne Vorkommen einer Serie, die geändert oder gelöscht sind.
CREATE TABLE local_event_exception (
    account_id TEXT NOT NULL,
    event_id   TEXT NOT NULL,
    day        TEXT NOT NULL,  -- Tag, an dem das Vorkommen nach der Regel läge, YYYY-MM-DD
    fields     TEXT,           -- JSON der geänderten Felder; NULL: gelöscht
    PRIMARY KEY (account_id, event_id, day),
    FOREIGN KEY (account_id, event_id) REFERENCES local_event (account_id, id) ON DELETE CASCADE
);
