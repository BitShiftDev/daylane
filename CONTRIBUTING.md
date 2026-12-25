# Mitarbeiten

Danke für dein Interesse an Daylane. Fehlerberichte und Vorschläge sind als
Issue willkommen, Änderungen als Pull Request.

## Ablauf

1. Für größere Änderungen zuerst ein Issue eröffnen und den Ansatz abstimmen.
2. Einen Branch von `main` anlegen und die Änderung mit Tests umsetzen.
3. Lokal prüfen:

   ```bash
   npm ci
   npm run build && npm run check:colors && npm run check:texts && npm run test:scripts && npm run typecheck && npm test -- --watch=false
   cargo fmt --manifest-path src-tauri/Cargo.toml --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --locked
   ```

4. Pull Request gegen `main` öffnen. CI und Sicherheitsprüfung müssen grün
   sein, bevor er gemergt wird.

## Regeln

- Code, Kommentare, Commit-Nachrichten und Dokumentation sind auf Deutsch. Das
  README gibt es zweimal, `README.md` auf Englisch und `README.de.md` auf Deutsch;
  Änderungen gehören in beide.
- Keine echten Postfachdaten, Namen oder Adressen in Tests, Fixtures oder
  Screenshots; nur erfundene Daten und `example`-Domains.
- Farben nur über die Farbrollen in `src/colors.css`, siehe
  [docs/entwicklung.md](docs/entwicklung.md#farben).
- Texte der Oberfläche und des Kerns nur in den Textdateien, auf Deutsch und
  Englisch, siehe [docs/entwicklung.md](docs/entwicklung.md#texte-und-sprachen).
- Keine Secrets, Tokens oder echten Client-IDs ins Repository.
- Neue Abhängigkeiten nur mit Begründung im Pull Request und mit einer
  Lizenz, die `src-tauri/deny.toml` bzw. die Dependency Review erlaubt.
- Neue Tauri-Kommandos brauchen einen eigenen Eintrag in
  `src-tauri/capabilities/default.json` und prüfen ihre Argumente im Kern.
  Ob alle Listen übereinstimmen, prüft `cargo test`.
- Sicherheitslücken nicht als Issue, sondern wie in [SECURITY.md](SECURITY.md)
  beschrieben melden.

Mit einem Beitrag stimmst du zu, dass er unter der Lizenz des Projekts
(GPL-3.0-or-later) veröffentlicht wird.

Mehr zu Build, Tests und Releases: [docs/entwicklung.md](docs/entwicklung.md).
