-- Ungelesene Mails zählt Daylane auch je Label, und dort über alle Ordner hinweg. Ohne diesen
-- Index müsste es dafür jede Mail des Kontos ansehen.
CREATE INDEX message_unread ON message (account_id, folder_id, id) WHERE is_read = 0;
