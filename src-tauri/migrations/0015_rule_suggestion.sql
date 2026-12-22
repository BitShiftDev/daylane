-- Was jemand von Hand aus dem Posteingang weggeräumt hat, ein Eintrag je
-- Aktion und Absender. Daraus schlägt Daylane Regeln vor (sync/rule_habits.rs).
-- Einträge verschwinden nach einer Frist und mit dem Abschalten der Vorschläge.
CREATE TABLE rule_filing (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    address    TEXT NOT NULL,     -- klein geschrieben
    name       TEXT,
    folder_id  TEXT NOT NULL,     -- wohin
    unread     INTEGER NOT NULL   -- 1: ungelesen weggeräumt
);

CREATE INDEX rule_filing_by_address ON rule_filing (account_id, address, id);

-- Absender, für die jemand keine Regel vorgeschlagen haben will.
CREATE TABLE rule_declined (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    address    TEXT NOT NULL,     -- klein geschrieben
    PRIMARY KEY (account_id, address)
);
