-- Was zeigt, ob eine Mail aus ihrem Entwurf bei Gmail heraus gesendet wurde, steht schon mit jedem
-- Speichern da, nicht erst mit der Anfrage zum Senden (`GmailTrace`). Bisher konnte kein
-- Google-Konto senden; was in der Spalte steht, stammt höchstens aus Versuchen.
UPDATE outbox SET gmail_send = NULL;
ALTER TABLE outbox RENAME COLUMN gmail_send TO gmail_trace;
