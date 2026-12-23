-- Bilder im Text einer ausgehenden Mail liegen wie Anhänge in der Outbox. Der
-- Text verweist mit `cid:<content_id>` auf sie. Ohne Angabe ist es ein
-- gewöhnlicher Anhang.
ALTER TABLE outbox_attachment ADD COLUMN content_id TEXT;
