# Änderungen

Format nach [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
Versionen nach [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

### Hinzugefügt

- Lokale Datenbank mit SQLCipher verschlüsselt (AES-256); der Schlüssel liegt
  im Schlüsselbund. Eine bestehende unverschlüsselte Datenbank wird beim
  ersten Start übernommen.
- Dokumentation: Architektur, Betrieb, Sicherheitskonzept, Datenschutz,
  Entwicklung, `SECURITY.md`, `CONTRIBUTING.md`
- Sicherheitsprüfung in der CI: CodeQL, `cargo audit`, `cargo deny`,
  `npm audit`, gitleaks, Dependency Review, SBOM (CycloneDX)
- Releases mit SHA256-Prüfsummen, SBOM und Herkunftsnachweis

### Geändert

- README auf Überblick gekürzt, Funktionsbeschreibung nach
  `docs/funktionen.md`, Projektplan und Mockup nach `docs/planung/`
- Alle GitHub Actions auf Commit-SHA gepinnt

## [0.1.0]

Erste Version (noch nicht veröffentlicht): Mail, Kalender und Kontakte eines
Microsoft-365-Kontos mit Offline-Kopie, Outbox, Suche, Benachrichtigungen und
Einstellungen.
