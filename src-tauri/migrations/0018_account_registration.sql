-- App-Registrierung, mit der das Refresh-Token eines Kontos geholt wurde. Es
-- gilt nur für diese Client-ID. NULL: aus der Zeit davor; der nächste Start
-- trägt die geltende Einrichtung nach.
ALTER TABLE account ADD COLUMN client_id TEXT;
ALTER TABLE account ADD COLUMN tenant TEXT;
-- Wann das Konto dazukam, UTC; daraus folgt die Reihenfolge. NULL: das Konto
-- aus der Zeit davor, es steht vorn.
ALTER TABLE account ADD COLUMN signed_in_at TEXT;
