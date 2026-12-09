# Daylane

Desktop-Client für Linux mit Mail, Kalender und Kontakten eines Microsoft-365-Kontos.
Gebaut mit Tauri 2 (Rust) und Angular 22.

## Entwickeln

```bash
npm install
npm run tauri dev
```

## Aufbau

- `src/app/features/{mail,calendar,contacts}`: Angular-Oberfläche je Bereich
- `src-tauri/src/{auth,graph,sync,db,commands}`: Rust-Kern (Anmeldung, Graph-Client, Sync, SQLite, Tauri-Kommandos)

Projektplan und Mockup liegen in `docs/`.
