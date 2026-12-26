-- Wo das Postfach eines IMAP-Kontos liegt und mit welchem Namen es sich dort
-- anmeldet. Das Passwort steht nur im Schlüsselbund.
CREATE TABLE imap_account (
    account_id TEXT PRIMARY KEY REFERENCES account (id) ON DELETE CASCADE,
    host       TEXT NOT NULL,
    port       INTEGER NOT NULL,
    user_name  TEXT NOT NULL
);
