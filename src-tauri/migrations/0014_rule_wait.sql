-- Regeln mit Wartezeit („nach 7 Tagen“): welche neue Mail welche Regel noch
-- vor sich hat. Entsteht beim Eintreffen, damit eine neue Regel nicht den
-- Bestand umräumt, und verschwindet, sobald die Regel dran war. Wer eine Mail
-- danach zurücklegt, behält sie also.
CREATE TABLE rule_wait (
    account_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    rule_id    TEXT NOT NULL,
    PRIMARY KEY (account_id, rule_id, message_id),
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE,
    FOREIGN KEY (account_id, rule_id) REFERENCES mail_rule (account_id, id) ON DELETE CASCADE
);

CREATE INDEX rule_wait_by_message ON rule_wait (account_id, message_id);

-- Kategorien, die Regeln einer Mail gegeben haben; JSON-Array aus Zeichenketten.
ALTER TABLE rule_log ADD COLUMN added_categories TEXT NOT NULL DEFAULT '[]';
