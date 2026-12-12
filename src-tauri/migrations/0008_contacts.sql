-- Kontaktordner des Kontos. Graph nennt unter /me/contactFolders nur die
-- Ordner im Standardordner „Kontakte“; den Standardordner ermittelt der
-- Client selbst (`is_default`). Die Liste wird bei jedem Abgleich vollständig geholt.
CREATE TABLE contact_folder (
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id           TEXT NOT NULL,
    parent_id    TEXT,
    display_name TEXT,
    is_default   INTEGER NOT NULL DEFAULT 0,
    position     INTEGER NOT NULL DEFAULT 0,  -- Reihenfolge wie beim Anbieter
    PRIMARY KEY (account_id, id)
);

-- Kontakte, je Ordner per `contacts/delta` abgeglichen. Listen und Anschriften
-- als JSON. Eine leere Zeichenkette heißt: beim Anbieter geleert. So kann ein
-- Upsert „nicht geliefert“ (NULL, alter Wert bleibt) davon unterscheiden.
-- Kein Fremdschlüssel auf contact_folder, aus demselben Grund wie bei message.
CREATE TABLE contact (
    account_id         TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id                 TEXT NOT NULL,
    folder_id          TEXT NOT NULL,
    display_name       TEXT,
    given_name         TEXT,
    middle_name        TEXT,
    surname            TEXT,
    nick_name          TEXT,
    title              TEXT,     -- Anrede oder Titel, z. B. „Dr.“
    generation         TEXT,     -- Namenszusatz, z. B. „jun.“
    file_as            TEXT,     -- „Speichern unter“, bestimmt die Sortierung in Outlook
    email_addresses    TEXT,     -- JSON-Array aus {name, address}
    im_addresses       TEXT,     -- JSON-Array aus Zeichenketten
    business_phones    TEXT,     -- JSON-Array aus Zeichenketten
    home_phones        TEXT,     -- JSON-Array aus Zeichenketten
    mobile_phone       TEXT,
    company_name       TEXT,
    department         TEXT,
    job_title          TEXT,
    office_location    TEXT,
    profession         TEXT,
    manager            TEXT,
    assistant_name     TEXT,
    spouse_name        TEXT,
    business_home_page TEXT,
    business_address   TEXT,     -- JSON {street, city, state, postalCode, countryOrRegion}
    home_address       TEXT,
    other_address      TEXT,
    birthday           TEXT,     -- YYYY-MM-DD
    personal_notes     TEXT,
    categories         TEXT,     -- JSON-Array aus Zeichenketten
    change_key         TEXT,
    modified_at        TEXT,     -- lastModifiedDateTime, UTC
    PRIMARY KEY (account_id, id)
);

CREATE INDEX contact_by_folder ON contact (account_id, folder_id);

-- Volltextsuche für die Kontaktliste und Adressvorschläge. Präfix-Indizes,
-- weil Vorschläge schon nach zwei, drei Buchstaben gesucht werden.
-- rowid ist die rowid des Kontakts in `contact`.
CREATE VIRTUAL TABLE contact_search USING fts5(
    name, emails, company, phones,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TRIGGER contact_search_insert AFTER INSERT ON contact BEGIN
    INSERT INTO contact_search (rowid, name, emails, company, phones)
    VALUES (
        new.rowid,
        concat_ws(' ', new.display_name, new.given_name, new.middle_name, new.surname,
                  new.nick_name, new.file_as),
        (SELECT group_concat(concat_ws(' ', json_extract(e.value, '$.name'),
                                            json_extract(e.value, '$.address')), ' ')
         FROM json_each(coalesce(nullif(new.email_addresses, ''), '[]')) e),
        concat_ws(' ', new.company_name, new.department, new.job_title),
        (SELECT group_concat(p.value, ' ')
         FROM json_each(json_array(json(coalesce(nullif(new.business_phones, ''), '[]')),
                                   json(coalesce(nullif(new.home_phones, ''), '[]')),
                                   json_array(coalesce(new.mobile_phone, '')))) l,
              json_each(l.value) p
         WHERE p.value <> '')
    );
END;

CREATE TRIGGER contact_search_update AFTER UPDATE ON contact BEGIN
    DELETE FROM contact_search WHERE rowid = old.rowid;
    INSERT INTO contact_search (rowid, name, emails, company, phones)
    VALUES (
        new.rowid,
        concat_ws(' ', new.display_name, new.given_name, new.middle_name, new.surname,
                  new.nick_name, new.file_as),
        (SELECT group_concat(concat_ws(' ', json_extract(e.value, '$.name'),
                                            json_extract(e.value, '$.address')), ' ')
         FROM json_each(coalesce(nullif(new.email_addresses, ''), '[]')) e),
        concat_ws(' ', new.company_name, new.department, new.job_title),
        (SELECT group_concat(p.value, ' ')
         FROM json_each(json_array(json(coalesce(nullif(new.business_phones, ''), '[]')),
                                   json(coalesce(nullif(new.home_phones, ''), '[]')),
                                   json_array(coalesce(new.mobile_phone, '')))) l,
              json_each(l.value) p
         WHERE p.value <> '')
    );
END;

CREATE TRIGGER contact_search_delete AFTER DELETE ON contact BEGIN
    DELETE FROM contact_search WHERE rowid = old.rowid;
END;
