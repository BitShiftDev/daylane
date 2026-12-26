-- Worüber ein IMAP-Konto sendet; das Passwort ist dasselbe. Leer bei Konten, die
-- dazukamen, bevor Daylane über IMAP senden konnte.
ALTER TABLE imap_account ADD COLUMN smtp_host TEXT;
ALTER TABLE imap_account ADD COLUMN smtp_port INTEGER;
ALTER TABLE imap_account ADD COLUMN smtp_encryption TEXT;  -- 'tls' oder 'starttls'
ALTER TABLE imap_account ADD COLUMN smtp_user_name TEXT;
