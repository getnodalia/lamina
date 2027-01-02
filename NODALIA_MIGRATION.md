# Nodalia migration: Lámina

Category: secondary app.
Status: renamed to Lámina throughout, own release workflows, as of 2026-11-13. Evidence: the
pull request that adds this file.

## Current state

2027-01-01 · Foundation `97dd9b9d` · Background removal now shares the renderer’s bounded Raster reader. Ordinary RGB8 PNGs expand from progressive rows directly into the working RGBA image. A failed final checksum discards the result. The command still rejects pictures over 16 MP before decoding. Album creation uses the dimensions of each validated photo and retains the SVG default. Compression keeps native channel depth. The Cargo pins are unchanged.

2026-12-31 · Foundation `7297f099` · The native presentation reader and writer use Foundation's `nodalia-lamina-format` 1.0. The edit and reopen test checks all three historical packages, including the five media and chart entries in each. The manifest schema remains at version 1. OPC, PPTX, RTF, SVG and native presentations retain the shared ZIP and text decoding revisions from `97dd9b9d`.

2026-12-31 · `nodalia-raster` · Lámina passes clipboard and screenshot pixels directly from NodUI to Foundation Raster. Both paths avoid one full RGBA copy and check the pixel count before encoding. The 16 MP paste limit and screenshot reservations are unchanged. NodUI exposes the packed premultiplied RGBA bytes through `ColorImage::as_raw`. The renderer passes them to the same untagged PNG encoder as owned images.

2026-12-31 · Foundation `97dd9b9d` · PPTX, OPC, RTF, SVG, XLSX and native documents now share the raster engine revision for document compression and text decoding. The lockfile drops the extra ZIP, codepage, deflate and inflate entries. The adapter sources are unchanged. Run `python3 scripts/provenance.py consumers --fail-on-split` in Foundation with this Cargo.lock to check for duplicate revisions.

2026-12-31 · `nodalia-raster` · Lámina reduces large non-interlaced PNG pictures as Foundation reads their rows. Compression, artistic effects and background removal now use the native BMP reader where supported. Tests cover a damaged PNG trailer, colour under transparent pixels and the editing pixel budget. Adam7 files keep the full decoder. The low-height and extreme-width paths retain the previous filter.

2026-12-31 · `nodalia-raster` · Foundation reads RLE4, RLE8, RGB555 and RGB565 directly into slide surfaces at native size. Unadjusted opaque pictures skip premultiplication. Tests cover alpha inversion and invalid runs.

2026-12-30 · `nodalia-raster` · Uncompressed Windows BMPs can fill a slide surface directly. Tests cover bounded decoding, missing data and alpha inversion before premultiplication.

2026-12-30 · `nodalia-raster` · Foundation reduces slide pictures and animated GIF frames with one intermediate float row. The filter keeps straight samples until slide adjustments finish. Tests compare uneven reductions and alpha inversion with the reference filter.

Pure-Rust presentation app (egui), MIT OR Apache-2.0. Cargo git dependencies come from
getnodalia/foundation and nodalia-design. The gate, FreeBSD, Nix, packaging lint, AGENTS.md and
git-sources checks call getnodalia/foundation's reusable workflows pinned by commit. Releases run
on Lámina's own workflows (`release-auto.yml` with Foundation's release-tag and release-publish,
then `release-linux.yml`, `release-macos.yml` and `release-windows.yml`). Every name is Lámina's,
internal ones included. There is no upstream sync.

A new presentation is saved as PowerPoint (`.pptx`), the standard format, as Letra keeps `.docx`
(decision of 2026-11-13). Lámina's own format, which keeps everything, is `.lamina` and stays
one choice away in Save As; `.deckcraft` and `.slidecraft` files still open.

Resolved: fonts, translations and the shared libraries come from getnodalia/foundation's vendor branches, and nothing in `Cargo.toml` names another organisation.

## Technical debt

- Windows ARM64 is not packaged yet (the inherited workflow was removed); `release-windows.yml`
  builds x64.
- The macOS bundle folder is `Lamina.app` (ASCII), so the in-app updater finds it whatever
  Unicode form the disk image stores; the name people see in the Dock and menu bar is Lámina.

## Reusable Nodalia components

2027-01-02 · Foundation `f87f0b39` · Lámina uses `nodalia-jpeg` for slide export and
picture recompression. It borrows opaque pixels, preserves full chroma and writes
the requested print density for slides. The optimized encoder stores a table of
symbols, so images above 262,144 padded 8 × 8 units keep the streaming encoder.
`nodalia-gif` takes ownership of each composited frame and writes the animation
one slide at a time. It still uses the `gif` crate for palette quantization and
encoding. The desktop app uses `image` directly only in tests. Rendering and
picture editing still use it for decoding, resizing and large JPEG output.

The command engine uses Foundation’s `nodalia-base64`. The app strips data URL prefixes
and retains the existing command alphabet and padding rules through `decode_compat`.

getnodalia/foundation (vendored crates, fonts, reusable workflows); getnodalia/nodalia-design
(theme, icons, `nodalia-update`).

## NDL work pending

The interface in the Nodalia Design Language: islands, the hamburger menu with About,
Preferences and Keyboard shortcuts, NDL window controls on Linux only, the global menu over D-Bus.

## Recommended order

1. The interface in NDL.
2. A Windows ARM64 package.
