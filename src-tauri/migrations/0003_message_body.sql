-- Text einer Mail, bei Bedarf oder vorab nachgeladen. Getrennt von `message`,
-- damit Listen schnell bleiben. Verschwindet die Mail, verschwindet ihr Text.
CREATE TABLE message_body (
    account_id   TEXT NOT NULL,
    message_id   TEXT NOT NULL,
    content_type TEXT NOT NULL,  -- 'html' oder 'text', wie vom Anbieter geliefert
    content      TEXT NOT NULL,  -- unbereinigt; bereinigt wird erst bei der Anzeige
    fetched_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (account_id, message_id),
    FOREIGN KEY (account_id, message_id) REFERENCES message (account_id, id) ON DELETE CASCADE
);
