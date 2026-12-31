-- Berechtigungen, die jemand bei der Anmeldung erteilt hat, durch Leerzeichen
-- getrennt. Bei Google lassen sie sich einzeln abwählen. NULL bei allen anderen.
ALTER TABLE account ADD COLUMN granted_scopes TEXT;
