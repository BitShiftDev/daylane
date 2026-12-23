-- Ein geteiltes Postfach steht erst dann unter „Alle Konten“, wenn es jemand
-- einschaltet; die eigenen Konten stehen dort immer.
ALTER TABLE account ADD COLUMN mailbox_joint INTEGER NOT NULL DEFAULT 0;
