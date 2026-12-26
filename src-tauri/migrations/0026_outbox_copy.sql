-- Senden über einen Mailserver (SMTP). `accepted` heißt: Der Server hat die Mail
-- angenommen; sie geht auf keinen Fall noch einmal hinaus, nur die Kopie in „Gesendet“
-- fehlt noch. Dazu gibt es einen neuen `status`: 'unclear', wenn die Verbindung abriss und
-- offen ist, ob die Mail hinausging. Dann entscheidet der Nutzer.
ALTER TABLE outbox ADD COLUMN accepted INTEGER NOT NULL DEFAULT 0;

-- Die Mail genau so, wie sie hinausging, bis sie in „Gesendet“ liegt. Eine eigene Tabelle,
-- damit nicht jede Änderung an `outbox` den ganzen Inhalt neu schreibt. Fehlt sie, legt
-- der Server die Kopie selbst ab.
CREATE TABLE outbox_copy (
    account_id TEXT NOT NULL,
    outbox_id  TEXT NOT NULL,
    sent_at    INTEGER NOT NULL,  -- Sekunden seit 1970
    content    BLOB NOT NULL,
    PRIMARY KEY (account_id, outbox_id),
    FOREIGN KEY (account_id, outbox_id) REFERENCES outbox (account_id, id) ON DELETE CASCADE
);
