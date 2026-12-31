-- Gmail ordnet Mails nicht in Ordner, sondern gibt ihnen beliebig viele Labels.
-- Daylane rechnet daraus einen Platz (`message.folder_id`) und merkt sich die
-- Labels daneben.
CREATE TABLE gmail_label (
    account_id         TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id                 TEXT NOT NULL,
    name               TEXT NOT NULL,
    kind               TEXT,  -- `system` (von Gmail selbst) oder `user`
    list_visibility    TEXT,  -- in der Leiste: `labelShow`, `labelShowIfUnread` oder `labelHide`
    message_visibility TEXT,  -- an der Mail: `show` oder `hide`
    text_color         TEXT,  -- #rrggbb
    background_color   TEXT,
    PRIMARY KEY (account_id, id)
);

-- Alle Labels einer Mail, auch die von Gmail selbst wie `UNREAD`. Kein
-- Fremdschlüssel auf gmail_label: Eine Mail kann ein Label tragen, das der
-- Abgleich noch nicht kennt.
CREATE TABLE message_label (
    account_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    label_id   TEXT NOT NULL,
    PRIMARY KEY (account_id, message_id, label_id),
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE
) WITHOUT ROWID;

CREATE INDEX message_label_by_label ON message_label (account_id, label_id);

-- Mails, von denen Daylane weiß, die es aber noch nicht geholt hat. So geht der
-- erste Abgleich nach einem Abbruch dort weiter, wo er war.
CREATE TABLE gmail_missing (
    position        INTEGER PRIMARY KEY,  -- in der Reihenfolge von Gmail, die neuesten zuerst
    account_id      TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    folder_id       TEXT NOT NULL,        -- in der Liste dieses Ordners stand sie
    message_id      TEXT NOT NULL,
    has_attachments INTEGER NOT NULL,
    is_new          INTEGER NOT NULL,     -- kam nach dem ersten Abgleich an; geht vor
    is_unreadable   INTEGER NOT NULL DEFAULT 0,  -- nicht noch einmal versuchen
    UNIQUE (account_id, folder_id, message_id)
);

-- Stand des Postfachs vor der ersten Mailliste. Ab hier meldet Gmail, was sich
-- seither geändert hat.
ALTER TABLE account ADD COLUMN gmail_history_id TEXT;

-- 1: Von diesem Bestand fehlen noch ältere Einträge; `delta_link` sagt, wie es weitergeht.
ALTER TABLE sync_state ADD COLUMN is_partial INTEGER NOT NULL DEFAULT 0;
