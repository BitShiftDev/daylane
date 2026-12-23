-- Hat jemand die App-Registrierung für dieses Konto selbst eingetragen? Nur
-- dann gilt sie auch bei einer neuen Anmeldung; sonst nimmt die Anmeldung, was
-- Daylane dann mitbringt.
ALTER TABLE account ADD COLUMN own_registration INTEGER NOT NULL DEFAULT 0;
