-- Rolle eines Standardordners (inbox, sentitems, drafts, …), unabhängig vom
-- übersetzten Anzeigenamen. Wird nach dem Ordnerabgleich gesetzt; Delta-Upserts
-- lassen die Spalte unberührt.
ALTER TABLE mail_folder ADD COLUMN well_known_name TEXT;

CREATE UNIQUE INDEX mail_folder_by_well_known_name
    ON mail_folder (account_id, well_known_name)
    WHERE well_known_name IS NOT NULL;
