-- 1: Ob die Mail Anhänge hat, weiß noch niemand. Daylane holt sie dann ganz und sieht nach.
ALTER TABLE gmail_missing ADD COLUMN attachments_unknown INTEGER NOT NULL DEFAULT 0;
