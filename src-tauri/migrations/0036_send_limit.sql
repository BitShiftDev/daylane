-- Der nächste Versuch einer wartenden Mail liegt so spät, weil das Konto sein Sendelimit erreicht
-- hat. Gilt nur, solange sie nach einem Versuch wartet.
ALTER TABLE outbox ADD COLUMN at_send_limit INTEGER NOT NULL DEFAULT 0;
