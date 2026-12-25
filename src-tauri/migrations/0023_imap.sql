-- Wo Ordner und Mails eines IMAP-Kontos auf dem Server liegen. Dort hat eine
-- Mail nur eine Nummer in ihrem Ordner, und die ändert sich beim Verschieben.
-- Daylane vergibt deshalb eigene IDs (`mail_folder.id`, `message.id`); hier
-- steht, was auf dem Server dazugehört.
CREATE TABLE imap_folder (
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id           TEXT NOT NULL,
    name         TEXT NOT NULL,  -- voller Name, geschrieben wie auf dem Server
    role         TEXT,           -- Standardrolle wie `inbox`, siehe mail_folder.well_known_name
    -- Gilt für alle Nummern im Ordner: Nennt der Server eine andere, hat er neu
    -- nummeriert. NULL: noch nicht bekannt.
    uid_validity INTEGER,
    PRIMARY KEY (account_id, id)
);

CREATE UNIQUE INDEX imap_folder_by_name ON imap_folder (account_id, name);

-- Kein Fremdschlüssel auf message: Der Eintrag entsteht, bevor der Abgleich die
-- Mail speichert.
CREATE TABLE imap_message (
    account_id TEXT NOT NULL,
    id         TEXT NOT NULL,
    folder_id  TEXT NOT NULL,     -- Ordner auf dem Server, auch wenn die Mail lokal schon woanders liegt
    uid        INTEGER,           -- NULL: liegt im Ordner, die Nummer ist aber noch nicht bekannt
    match_key  INTEGER NOT NULL,  -- woran die Mail ohne Nummer wiederzuerkennen ist
    PRIMARY KEY (account_id, id),
    FOREIGN KEY (account_id, folder_id) REFERENCES imap_folder (account_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX imap_message_by_uid ON imap_message (account_id, folder_id, uid);
CREATE INDEX imap_message_unnumbered ON imap_message (account_id, folder_id, match_key)
    WHERE uid IS NULL;

CREATE TRIGGER imap_folder_removed AFTER DELETE ON mail_folder BEGIN
    DELETE FROM imap_folder WHERE account_id = old.account_id AND id = old.id;
END;

-- Steht an der Mail noch etwas aus, etwa das Löschen selbst, braucht es den
-- Eintrag, um sie auf dem Server zu finden.
CREATE TRIGGER imap_message_removed AFTER DELETE ON message
WHEN NOT EXISTS (SELECT 1 FROM pending_op
                 WHERE account_id = old.account_id AND entity = 'mail' AND target_id = old.id)
BEGIN
    DELETE FROM imap_message WHERE account_id = old.account_id AND id = old.id;
END;

-- Unterhaltungen bildet Daylane bei IMAP selbst: Zu jeder Message-ID, die eine
-- Mail trägt oder nennt, die Unterhaltung (`message.conversation_id`). Statt der
-- Message-ID steht hier nur eine Prüfsumme. Einträge überdauern ihre Mail, damit
-- eine gelöschte Mail die Unterhaltung nicht zerreißt.
CREATE TABLE imap_reference (
    account_id      TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    reference       INTEGER NOT NULL,
    conversation_id TEXT NOT NULL,
    PRIMARY KEY (account_id, reference)
) WITHOUT ROWID;

CREATE INDEX imap_reference_by_conversation ON imap_reference (account_id, conversation_id);
