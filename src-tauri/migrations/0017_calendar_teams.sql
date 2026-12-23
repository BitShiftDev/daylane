-- Ob sich in einem Kalender Teams-Besprechungen anlegen lassen
-- (allowedOnlineMeetingProviders bei Graph). NULL, bis die Kalenderliste das
-- nächste Mal abgeglichen ist.
ALTER TABLE calendar ADD COLUMN teams_meetings INTEGER;
