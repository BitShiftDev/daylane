-- Entwürfe auf einem Mailserver. Eine Mail lässt sich dort nicht ändern: Jeder Stand ist
-- eine neue, die alte wird danach gelöscht. `draft_attempt` ist der Stand (`revision`), den
-- Daylane zuletzt abgelegt hat, solange offen ist, ob er ankam und die alte Mail weg ist.
ALTER TABLE outbox ADD COLUMN draft_attempt INTEGER;
