-- Entwürfe auf einem Mailserver. Eine Mail lässt sich dort nicht ändern: Jeder Stand ist
-- eine neue, die alte wird danach gelöscht. `draft_attempt` ist der Stand (`revision`), den
-- Daylane zuletzt abgelegt hat, solange offen ist, ob er ankam und die alte Mail weg ist.
ALTER TABLE outbox ADD COLUMN draft_attempt INTEGER;

-- Worauf ein Entwurf antwortet, den Daylane aus dem Postfach übernommen hat: Message-IDs als
-- JSON-Objekt {inReplyTo, references}. Die Bezugsmail selbst muss lokal nicht bekannt sein.
ALTER TABLE outbox ADD COLUMN answers TEXT;
