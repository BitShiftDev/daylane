-- Geteilte Postfächer stehen neben den Konten: mit eigenen Mails, Regeln und
-- Entwürfen, aber ohne eigene Anmeldung. Gelesen und gesendet wird mit der des
-- Kontos `shared_via`; `email` ist die Adresse des Postfachs. Geht das Konto,
-- gehen sie mit.
ALTER TABLE account ADD COLUMN shared_via TEXT REFERENCES account (id) ON DELETE CASCADE;

-- Was Daylane in einem geteilten Postfach von selbst tun darf. Andere sehen
-- jede Änderung, deshalb ist alles erst einmal aus.
ALTER TABLE account ADD COLUMN mailbox_notify INTEGER NOT NULL DEFAULT 0;
ALTER TABLE account ADD COLUMN mailbox_mark_read INTEGER NOT NULL DEFAULT 0;
ALTER TABLE account ADD COLUMN mailbox_rules INTEGER NOT NULL DEFAULT 0;
