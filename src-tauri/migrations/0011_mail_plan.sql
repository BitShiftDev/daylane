-- Mails, die einen Platz im Tag haben („einplanen“ in der neuen Oberfläche).
-- Die Uhrzeit bleibt lokal; beim Anbieter ist die Mail nur gekennzeichnet.
CREATE TABLE mail_plan (
    account_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    start_at   TEXT NOT NULL,     -- UTC, `YYYY-MM-DDTHH:MM:SSZ`
    flagged    INTEGER NOT NULL,  -- 1: Die Kennzeichnung kam erst mit dem Einplanen
    PRIMARY KEY (account_id, message_id),
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE
);
