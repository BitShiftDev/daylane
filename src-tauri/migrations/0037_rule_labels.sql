-- Eigene Labels (Gmail), die Regeln einer Mail gegeben haben; JSON-Array aus IDs.
ALTER TABLE rule_log ADD COLUMN added_labels TEXT NOT NULL DEFAULT '[]';
