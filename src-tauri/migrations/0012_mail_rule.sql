-- Regeln, die neue Mails im Posteingang sortieren. Sie enthalten Adressen und
-- Ordner und liegen deshalb hier, nicht in settings.json.
CREATE TABLE mail_rule (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id         TEXT NOT NULL,
    position   INTEGER NOT NULL,  -- kleinste zuerst
    name       TEXT NOT NULL,
    enabled    INTEGER NOT NULL,
    definition TEXT NOT NULL,     -- JSON mit Version, siehe rules.rs
    PRIMARY KEY (account_id, id)
);

-- Neue Mails, die noch keine Regel gesehen hat. Entsteht in derselben
-- Transaktion wie die Mail, damit ein abgebrochener Abgleich keine verliert.
CREATE TABLE rule_pending (
    account_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    PRIMARY KEY (account_id, message_id),
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE
);

-- Bis zu welcher Mail (received_at) der Posteingang schon abgeglichen war.
-- Was älter ist, gilt nicht als neu, auch nicht nach einem Neuabgleich.
-- NULL vor dem ersten vollständigen Abgleich.
ALTER TABLE account ADD COLUMN rules_since TEXT;
