<p align="center">
  <img src="src-tauri/icons/icon.svg" width="112" alt="">
</p>

<h1 align="center">Daylane</h1>

<p align="center">
  <strong>Your messages and events in one shared lane.</strong><br>
  Desktop client for Microsoft 365 and IMAP mailboxes on Linux: readable offline, encrypted locally, no telemetry.
</p>

<p align="center">
  <a href="https://github.com/BitShiftDev/daylane/releases/latest"><strong>Download</strong></a>
  · <a href="https://bitshiftdev.de/daylane">Website</a>
  · <a href="ROADMAP.md">Roadmap</a>
  · <a href="#documentation">Documentation</a>
  · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <a href="https://github.com/BitShiftDev/daylane/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fbitshiftdev.de%2Fdownloads%2Fdaylane.json" alt="Downloads"></a>
</p>

![A message is dragged from “Arrived” into the free slot at 10:30 and then hangs as a note below the day’s events](docs/screenshots/en/einplanen.gif)

A message is often a task that takes time. The calendar that holds this time
usually lives in another view. In Daylane, your day runs along the top across the
full width, with the messages no one has dealt with yet below it. Drag a message
into a free slot, and it has its place in the day.

**A good fit** if you work on Linux and want to plan your messages as part of your
day, with Microsoft 365 accounts, mailboxes with other providers, or both.

**Not a fit yet** if you need calendar and contacts from a provider other than
Microsoft, or use Windows or macOS.

The interface is available in English and German; you can switch in the settings.

| Free slots next to every message | The week as seven lanes |
| --- | --- |
| ![An open message with suggested free times from the calendar next to it](docs/screenshots/en/reading.png) | ![Seven stacked day lanes with an invitation open](docs/screenshots/en/calendar.png) |
| **All accounts in one inbox** | **Classic with folders and a list, if you prefer** |
| ![Shared inbox with the switcher for accounts and shared mailboxes open](docs/screenshots/en/accounts.png) | ![Folders, message list and reading pane side by side](docs/screenshots/en/classic.png) |

<sub>All images come from the demo mode with made-up data. There are more in
[docs/funktionen.md](docs/funktionen.md) (in German).</sub>

## What Daylane can do

- **Timeline:** Your day runs across the full width, with the messages no one has
  dealt with yet below it. You can put a message into a free slot in the calendar.
  If you prefer something more familiar, choose the classic layout in the settings
- **Mail:** Folders, conversations, reading with safe HTML display, writing,
  replying, forwarding, drafts, attachments, images in the text, signatures, undo
  send or send later, local search and search with the provider, archiving,
  moving, flagging, automatic replies
- **Mailboxes over IMAP:** GMX, WEB.DE, Gmail, iCloud, your own web host and others,
  with reading, filing, writing, drafts, rules and search. There are no
  contacts and no categories for these; a calendar that stays on your computer can be
  turned on for each account
- **Several accounts:** Personal accounts and those of any number of
  organisations side by side. Switch between them at the top of the window, or see
  them all together in one inbox, one calendar and one search
- **Signatures:** As many as you like, each with a name. For each account you choose
  one for new messages and one for replies, and you can switch while writing
- **Shared mailboxes:** Read, file and send on behalf of the mailbox, in the same
  switcher
- **Folders and printing:** Create, rename and delete folders; print messages or
  save them as PDF
- **Mail rules:** Move, archive, flag or categorise new messages, with a preview
  before saving, a history and “Undo”; for existing messages too. Suggestions for
  rules can be turned off, and the rules stay on your device
- **Calendar:** Day, week, month; create, change and delete events, respond to
  invitations, series, Teams meetings, attendees’ availability, reminders
- **Contacts:** Folders, search, creating, editing, deleting, address suggestions
  while you write
- **Your own colours:** Change the colours of the interface in the settings,
  separately for light and dark
- **Offline:** Synced data stays readable; changes wait in an outbox and go out as
  soon as the connection is back
- **Encrypted:** The local copy is stored in a database encrypted with SQLCipher,
  with the key, tokens and passwords in the keyring
- **No server of its own, no telemetry:** Daylane only talks to Microsoft Entra ID
  (sign-in) and Microsoft Graph and, for IMAP accounts, to your mail provider

## Installation

Packages for x86-64 are available under
[Releases](https://github.com/BitShiftDev/daylane/releases), each with SHA256
checksums, an SBOM and a provenance attestation. Daylane needs Linux from
Ubuntu 24.04, Debian 13, Fedora 40 or comparable, and a keyring such as GNOME
Keyring or KWallet.

```bash
# Verify
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify Daylane_*_amd64.deb --repo BitShiftDev/daylane

# Install
sudo apt install ./Daylane_*_amd64.deb      # Debian, Ubuntu
sudo dnf install ./Daylane-*.x86_64.rpm   # Fedora
chmod +x Daylane_*_amd64.AppImage && ./Daylane_*_amd64.AppImage
```

Daylane doesn’t update itself; new versions come as packages. Many companies and
universities only allow new applications once their IT department has approved
them; Daylane then shows the link for that. This, the Entra app registration,
configuration and storage locations are described in
[docs/betrieb.md](docs/betrieb.md) (in German).

## Roadmap

Planned are Gmail and Google Calendar with Google sign-in, calendars and contacts over
CalDAV and CardDAV, and sending from email aliases. More on this in
[ROADMAP.md](ROADMAP.md) (in German).

## Quick start for developers

```bash
npm ci
npm run tauri dev       # app with the Rust core, needs a client ID
npm run start:demo      # interface only, with made-up data, http://localhost:1420
```

Daylane consists of a core in Rust (Tauri 2) and an interface in Angular 22. Build,
tests, demo mode and the release process are described in
[docs/entwicklung.md](docs/entwicklung.md) (in German).

## Documentation

The documentation is in German.

| Document | Contents |
| --- | --- |
| [docs/architektur.md](docs/architektur.md) | Components, data flows, trust boundaries |
| [docs/betrieb.md](docs/betrieb.md) | Installation, Entra registration, configuration, storage locations, uninstalling |
| [docs/sicherheitskonzept.md](docs/sicherheitskonzept.md) | Threat model, safeguards, residual risks, audit tools |
| [docs/datenschutz.md](docs/datenschutz.md) | Processed data, storage, deletion, technical and organisational measures |
| [docs/funktionen.md](docs/funktionen.md) | Syncing, outbox, calendar, contacts and search in detail |
| [docs/entwicklung.md](docs/entwicklung.md) | Development, tests, CI, releases |
| [ROADMAP.md](ROADMAP.md) | What comes next |
| [SECURITY.md](SECURITY.md) | Reporting security vulnerabilities |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Contributing |
| [CHANGELOG.md](CHANGELOG.md) | Changes in each version |

The project plan and mockup from the early days are in
[docs/planung/](docs/planung/).

## Security

Please don’t report security vulnerabilities as a public issue. Use private
reporting on GitHub instead, as described in [SECURITY.md](SECURITY.md).

## Licence

Daylane is free software: you can redistribute it and/or modify it under the terms
of the GNU General Public License as published by the Free Software Foundation,
either version 3 of the License, or (at your option) any later version
(`GPL-3.0-or-later`).

Daylane is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. The full text is in [`LICENSE`](LICENSE).

Daylane is not a Microsoft product and is not affiliated with Microsoft.
Microsoft 365, Outlook and Entra are trademarks of Microsoft.
