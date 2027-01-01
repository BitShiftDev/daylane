-- Gmail soll die Mail senden: was danach zeigt, ob sie hinausging, als JSON (`GmailSend`). Steht
-- da, bevor die Anfrage hinausgeht.
ALTER TABLE outbox ADD COLUMN gmail_send TEXT;
