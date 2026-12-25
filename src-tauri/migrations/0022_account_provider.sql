-- Anbieter, über den ein Konto läuft; danach richtet sich, wie es sich
-- anmeldet. Alle bisherigen sind bei Microsoft.
ALTER TABLE account ADD COLUMN provider TEXT NOT NULL DEFAULT 'microsoft';
