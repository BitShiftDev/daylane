# Daylane

Desktop-Client für Linux mit Mail, Kalender und Kontakten eines Microsoft-365-Kontos.
Gebaut mit Tauri 2 (Rust) und Angular 22.

## Entwickeln

```bash
npm install
npm run tauri dev
```

## Anmeldung einrichten

Daylane braucht die Client-ID einer App-Registrierung in Microsoft Entra
(öffentlicher Client, Plattform „Mobile und Desktop“, Redirect-URI
`http://localhost`). Eingetragen wird sie in
`~/.config/io.github.BitShiftDev.daylane/config.json`:

```json
{ "clientId": "00000000-0000-0000-0000-000000000000", "tenant": "common" }
```

`tenant` ist optional (`common`, `organizations`, `consumers`, Tenant-ID oder
Domain). Die Umgebungsvariablen `DAYLANE_CLIENT_ID` und `DAYLANE_TENANT` haben
Vorrang vor der Datei. Ohne Client-ID startet die App und zeigt diesen Hinweis.

Das Refresh-Token liegt im Schlüsselbund (Secret Service), das Access-Token nur
im Speicher. Abmelden löscht beides und alle Daten des Kontos aus der Datenbank.

## Tests

```bash
cd src-tauri && cargo test
```

```bash
npm test -- --watch=false
```

Rust: Anmeldung und Graph-Client werden gegen nachgebaute Server (wiremock)
getestet, Sync und Parser gegen die Testdaten in `src-tauri/fixtures/graph`.

Angular: Vitest mit jsdom und Angular Testing Library, Testdateien als
`*.spec.ts` neben dem Quelltext. Die Rust-Kommandos ersetzt
`src/app/testing/mock-commands.ts` über `mockIPC` von Tauri.

## Aufbau

- `src/app/features/{mail,calendar,contacts}`: Angular-Oberfläche je Bereich
- `src/app/shared/icons`: eigenes Icon-Set (`icons.ts`) und `<dl-icon name="…" />`;
  im Entwicklungsmodus zeigt `/dev/icons` alle Icons in allen Größen
- `src-tauri/src/{auth,graph,sync,db,commands}`: Rust-Kern (Anmeldung, Graph-Client, Sync, SQLite, Tauri-Kommandos)

Projektplan und Mockup liegen in `docs/`.
