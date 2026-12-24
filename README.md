<div align="center">
  <a href="https://getnodalia.com">
    <img src="https://raw.githubusercontent.com/getnodalia/nodalia-web/main/assets/brand/nodalia-wordmark-badge.svg" width="150" alt="Nodalia">
  </a>
  <br><br>
  <img src="https://raw.githubusercontent.com/getnodalia/lamina/main/assets/app-icon/hicolor/512x512/apps/dev.danielmiguelt.Lamina.png" width="192" alt="Lámina">
  <h1>Lámina</h1>
  <p><strong>The presentation application of the Nodalia suite.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/status-early%20stage-orange" alt="Early stage">
    <img src="https://img.shields.io/badge/Rust-native-dea584?logo=rust&logoColor=black" alt="Native Rust">
    <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2ea44f" alt="MIT OR Apache-2.0">
  </p>

  <p>
    <a href="#overview">Overview</a> ·
    <a href="#download">Download</a> ·
    <a href="#build-and-run">Build</a> ·
    <a href="#project-status">Status</a> ·
    <a href="#the-nodalia-suite">Suite</a> ·
    <a href="#license">License</a>
  </p>
</div>

---

## Overview

**Lámina** is the presentation application of [Nodalia](https://getnodalia.com): a native app written in Rust,
with no account and no cloud. It runs on Linux, macOS and Windows, opens and saves `.pptx` by default,
and shares its start screen, Preferences and look with Letra and Celdas, the other Nodalia office apps.

<p align="center">
  <img src="https://raw.githubusercontent.com/getnodalia/nodalia-web/main/assets/screens/lamina/lamina-editor-light.jpg" width="900" alt="Lámina editing a slide in the light theme: the ribbon, slide thumbnails, a diagram of shapes on the canvas and the notes island">
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/images/home.png" alt="File › Home: new presentations from themes and templates, and recent files"><br><sub>File › Home, the start screen shared by the office apps</sub></td>
    <td width="50%"><img src="https://raw.githubusercontent.com/getnodalia/nodalia-web/main/assets/screens/lamina/lamina-editor-dark.jpg" alt="Lámina in the dark theme with a diagram of shapes"><br><sub>Dark mode, chosen in Preferences</sub></td>
  </tr>
</table>

- **Full presentations:** slides and sections, masters, shapes, text, tables, charts, pictures (SVG included), audio and video, transitions and animations.
- **Charts from your sheets:** build a chart from an `.xlsx`, `.csv` or `.tsv` range and update it when the file changes.
- **Eighteen starter decks:** calm, original presentations in English and Spanish, ready to edit.
- **`.pptx` first:** opens and saves PowerPoint files by default, and exports to PDF, images and the web, and prints handouts and notes.
- **Present:** Presenter View with notes, a timer and the next slide; rehearsed timings and custom shows.
- **Nodalia Design:** rounded islands, bold icons, light and dark themes, and Nodalia's own window controls on Linux.
- **AI assistant:** a chat beside your slides, with the whole presentation as context, that builds slides, writes notes and tidies layouts. You bring your own key (Claude, OpenAI, Gemini or a local Ollama model), kept in the system keychain; every change waits for your approval and a turn undoes in one click. Nodalia has no servers in between.
- **Agent control:** every action is a command, reachable from the command line, the control channel and MCP.

> [!IMPORTANT]
> **Lámina is at an early stage.** Keep copies of important presentations and report what breaks in
> [Issues](https://github.com/getnodalia/lamina/issues).

## Download

Installers for Linux (AppImage, `.deb`, `.rpm`), macOS (DMG) and Windows (`.msi`) are on the
[Releases](https://github.com/getnodalia/lamina/releases/latest) page and at
[getnodalia.com/lamina](https://getnodalia.com/lamina). Lámina updates itself from inside the app.

The macOS package is not signed: the first time, open Lámina with right-click › Open.

## Build and run

You need a recent stable Rust toolchain.

```bash
git clone https://github.com/getnodalia/lamina.git
cd lamina
cargo run --release -p lamina
```

## Project status

| Area | State |
|---|---|
| Package and binary names | Done: Lámina everywhere |
| App icon | Done: the face of Cicero, with two more drawings to choose in Preferences |
| Nodalia interface | Done: NDL islands, icons, window controls, global menu on Linux |
| Shared office resources | Done: File view, Home and Preferences shared with Letra and Celdas (nodalia-design) |
| Installable packages | Linux, macOS and Windows, released automatically |

## App icon

Nodalia app icons are drawings of historical figures, each suite with its own treatment.
Lámina's is Cicero, the great orator. Provenance and licence are in [`ATTRIBUTION.md`](ATTRIBUTION.md).

## The Nodalia suite

Lámina is one of the applications of [Nodalia](https://getnodalia.com), an independent software
project developed in public by [Daniel Miguel Tejedor](https://danielmigueltejedor.com).

## License

`MIT OR Apache-2.0`. See [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE) and
[`NOTICE`](NOTICE).

### Interface language

Preferences lets you choose English, Spanish or the desktop language. Spanish currently covers
File navigation and the Preferences controls; other parts of the interface remain in English.
The web build defaults to English unless a language is chosen explicitly.
