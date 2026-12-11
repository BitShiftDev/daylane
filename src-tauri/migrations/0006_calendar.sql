-- Kalender des Kontos. Graph kennt keinen Delta-Abgleich für die Liste,
-- sie wird bei jedem Abgleich vollständig geholt.
CREATE TABLE calendar (
    account_id    TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id            TEXT NOT NULL,
    name          TEXT,
    color         TEXT,     -- Farbname des Anbieters, z. B. lightBlue oder auto
    hex_color     TEXT,     -- vom Benutzer gewählte Farbe als #rrggbb, oft leer
    is_default    INTEGER NOT NULL DEFAULT 0,
    can_edit      INTEGER,
    owner_name    TEXT,
    owner_address TEXT,
    position      INTEGER NOT NULL DEFAULT 0,  -- Reihenfolge wie beim Anbieter
    PRIMARY KEY (account_id, id)
);

-- Termine im abgeglichenen Zeitraum: einzelne, Vorkommen und Ausnahmen von
-- Serien, wie calendarView sie liefert. Serienvorlagen werden nicht gespeichert.
-- Kein Fremdschlüssel auf calendar, aus demselben Grund wie bei message.
CREATE TABLE event (
    account_id         TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id                 TEXT NOT NULL,
    calendar_id        TEXT NOT NULL,
    series_master_id   TEXT,
    event_type         TEXT,     -- singleInstance, occurrence, exception
    subject            TEXT,
    body_preview       TEXT,
    body_type          TEXT,     -- html oder text
    body_content       TEXT,     -- unverändert vom Anbieter, HTML nicht bereinigt
    start_at           TEXT,     -- UTC, YYYY-MM-DDTHH:MM:SSZ
    end_at             TEXT,
    is_all_day         INTEGER,
    location           TEXT,
    organizer_name     TEXT,
    organizer_address  TEXT,
    attendees          TEXT,     -- JSON-Array aus {name, address, kind, response}
    response_status    TEXT,
    response_requested INTEGER,
    is_organizer       INTEGER,
    is_cancelled       INTEGER,
    show_as            TEXT,
    sensitivity        TEXT,
    is_online_meeting  INTEGER,
    join_url           TEXT,
    categories         TEXT,     -- JSON-Array aus Zeichenketten
    is_reminder_on     INTEGER,
    reminder_minutes   INTEGER,
    has_attachments    INTEGER,
    PRIMARY KEY (account_id, id)
);

CREATE INDEX event_by_calendar ON event (account_id, calendar_id);
CREATE INDEX event_by_start ON event (account_id, start_at);
