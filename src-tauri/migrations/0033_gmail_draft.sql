-- Ein Entwurf bei Gmail hat zwei IDs: Die der Mail darin (`remote_draft_id`) wechselt mit jedem
-- Speichern, die des Entwurfs bleibt. Leer, solange Daylane sie nicht kennt.
ALTER TABLE outbox ADD COLUMN gmail_draft_id TEXT;

-- Die Unterhaltung, in die der Entwurf gehört, und ihr Betreff. Mit einem anderen Betreff
-- beginnt bei Gmail eine neue.
ALTER TABLE outbox ADD COLUMN gmail_thread_id TEXT;
ALTER TABLE outbox ADD COLUMN gmail_thread_subject TEXT;

-- Woran der Stand `draft_attempt` bei Gmail wiederzuerkennen ist.
ALTER TABLE outbox ADD COLUMN draft_key INTEGER;
