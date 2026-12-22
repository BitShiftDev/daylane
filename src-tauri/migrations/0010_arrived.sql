-- „Angekommen“ in der neuen Oberfläche. Der Beginn wird beim ersten Öffnen
-- festgelegt, damit alte Mails die Ansicht nicht fluten; der Ordner für
-- Erledigtes nur gewählt, wenn das Postfach keinen Archivordner hat.
ALTER TABLE account ADD COLUMN arrived_since TEXT;   -- UTC, wie message.received_at
ALTER TABLE account ADD COLUMN done_folder_id TEXT;

-- Absender, die jemand von Hand zu „Von Menschen“ oder „Automatisch“ sortiert
-- hat; für alle übrigen entscheidet eine Regel in der Oberfläche.
CREATE TABLE sender_group (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    address    TEXT NOT NULL,     -- klein geschrieben
    is_person  INTEGER NOT NULL,  -- 1: Mensch, 0: automatisch
    PRIMARY KEY (account_id, address)
);
