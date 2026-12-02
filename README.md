# Lela File Convertor

Batch image and video converter/compressor with a native Rust + egui interface. Point it at a folder, tune the image and video settings, and convert everything at once with live per-file progress and cancellation. ffmpeg is bundled, so the packaged app needs nothing installed.

## Features

- Modern, responsive desktop UI with **light and dark themes**, an integrated macOS window bar, inline icons, and independently resizable settings/inspector panels. The inspector changes width only when you drag its left edge; the settings panel has a scrollbar gutter so controls are never covered. Loading thumbnails or video frames never changes panel width.
- Search, subfolder scanning, icon-led media/status filters, view toggles, and selection controls all live in the file-list filter section. The settings sidebar is collapsible and uses visible info tooltips instead of permanent helper text.
- Folder scan (optional subfolders), drag-and-drop, and **multiple folders at once**; use Add folders to append several roots and Rescan to rescan them all.
- **List and grid views**, with list mode rendered as flat table rows and thin separators (not rounded cards). The bounded scroll viewport has a right scrollbar gutter, partial-row clipping at the window edge, a resizable name column, sortable headers, mark ranges/toggles with Shift/Cmd/Ctrl, drag-marking across rows, and bulk select/none/invert. Trackpad rubber-banding uses egui’s kinetic physics; mouse-wheel scrolling does not rubber-band.
- Selection is separate from marking: clicking a bookmark cell, row, or Shift/Cmd-clicking and dragging across rows marks files without changing batch inclusion; checkboxes toggle inclusion. A blue bookmark column marks files, while included rows use an amber checkbox, amber fill, and amber bottom-bar counter. Right-floating **Selection ▾** and **Marking ▾** menus provide select/deselect/invert plus mark/unmark/invert, merge marked into the current selection, and replace the selection with marked files. Row context menus, Delete-key removal, remove-from-list, conversion, and **delete converted originals** all operate only on the filtered selection.
- Image compression/conversion: HEIC/HEIF input plus JPEG, PNG, WebP, and AVIF output, with quality control, **auto-orient from EXIF**, resizing (long edge / width / height / percent), **optional unsharp masking after downscale**, metadata stripping, and same-format "keep only if smaller" protection. Format conversions always produce an output, so HEIC→JPEG is not silently skipped. Animated GIFs become animated WebP.
- Optional **minimum file size and minimum long-edge resolution** for images, plus **minimum file size and minimum duration** for videos; smaller files are marked skipped instead of converted.
- **Reconversion guard:** files whose names match the current output prefix/suffix or whose paths match the output subfolder are flagged, left unselected, and shown in a review dialog. They are hard-skipped during conversion unless explicitly allowed, and output naming never appends a duplicate prefix/suffix, so `_min_min_min` cannot accumulate. Use **Bulk rename** to strip or add prefixes/suffixes without overwriting anything.
- Video conversion: MP4, MKV, WebM; H.264, H.265, AV1, VP9, and macOS hardware encoders; CRF, average bitrate, or **target file size** (two-pass). Embedded subtitles can be stripped, kept as tracks, or burned in. Per-file trim drafts and modified/created timestamp preservation are supported; creation-time preservation on macOS is best-effort.
- Per-file progress, speed, cancellation, error details, and aggregate savings.
- Icon-led filters for media kind and status (Ready, Queued, Converting, Done, Issues) that stay visible alongside a red remove-from-list action. The bottom batch bar floats the loaded-folder route, file counter, selection and file sizes, queue/done/issue totals, saved bytes, conversion controls, and original deletion without an inner card.
- Two focused settings tabs, **Photos** and **Videos**, each with its own presets, encode settings, and output rules. There is no separate Output or Presets tab. Photo presets apply only to photos and video presets only to videos; the preset sections are collapsible and collapsed by default. Presets can be renamed, deleted, and restored, and they capture that media type's output rules. Settings, theme, view mode, panel sizes, and the name-column width are remembered.
- **Per-file edit drafts**: rotate images with a one-click 90° button and crop them with a live crop overlay, and trim videos with start/end controls and a trim-range bar. Drafts are keyed by path, persisted, marked with a pencil in the file list, applied to the encoded output, and can be saved explicitly or reset.
- Rotation is previewed in the inspector and applied before cropping and resizing; trim is applied with accurate output-side seeking, and target-size encoding uses the trimmed duration.
- Lazy thumbnails and video metadata probing keep large folders responsive. Visible thumbnails request immediately, a prefetch window queues rows above/below the viewport, queued visible entries are promoted ahead of offscreen work, four workers decode at thumbnail size, texture uploads are capped per frame, and a disk thumbnail cache makes revisits and rescans fast. Selected thumbnails are prioritized, and a cached video poster appears while the trim preview loads.
- Separate photo/video output options include destination, optional subfolder, prefix, suffix, folder mirroring, existing-file policy, **Preserve file timestamps**, MP4 web-faststart for video, and a red **Delete originals after successful conversion** switch. A live filename pill under the naming fields shows the source-to-output result. Video workers live under a separate **Performance** section rather than inside output settings. **Reuse original names when deleting** is dependent on that switch: it is grayed out and forced off while automatic deletion is off, and is off by default when enabled. A preflight confirmation warns before any batch that will delete sources or replace existing outputs.
- **Bulk rename modal** (overflow menu or the bottom **Rename** action): previews renames for the selected filtered files, targeting converted outputs when they exist and source files otherwise. It can remove or add prefixes and suffixes, replace text, and apply only when every rename is conflict-free. Existing files are never overwritten; resolve collisions by changing the rules or deleting/moving the conflicting file first. When originals are deleted, list rows switch to their output names, so the renamed result is visible immediately.
- A silent video preview in the inspector with play/pause, frame stepping, scrubbing, playback speed, looping, trim-aware source-time readout, and an “open in player” action for full playback with audio. The preview stays a short low-resolution window (up to six seconds from the trim start) so it stays responsive; the full video is not loaded into the inspector.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Cmd/Ctrl+O | Open a folder |
| Cmd/Ctrl+Enter | Start the batch |
| Cmd/Ctrl+A | Select all files |
| Click a row | Mark/focus without changing inclusion |
| Shift-click | Mark a range |
| Cmd/Ctrl-click | Toggle a mark |
| Delete / Backspace | Remove selected files from the list |
| Escape | Cancel a running batch |

## Design notes

The interface is a small in-house egui 0.37 design system: tokens for light/dark palettes, rounded surfaces, status pills, switches, segmented controls, a slim window bar, and a virtualized file list. Icons use the bundled Material Design Icons font. Edits stay non-destructive: the inspector mutates a draft, and the encoder builds its filter chain (rotate → crop → resize) or trim window from that draft. Output settings live inside each media type, so presets and batch jobs always carry their own destination and naming rules.

The published `egui_components` crate targets egui 0.35 and `egui_icons` targets egui 0.36, so neither can plug into this app's egui 0.37 widget tree (and they cannot coexist with each other). Rather than downgrade the working app, the MDI icon font from `egui_icons` is bundled directly and the component language was ported to 0.37.

On macOS the title bar is transparent and full-size, keeping the native traffic lights while the app's brand strip sits underneath. Other platforms keep the native window controls and draw the same slim brand strip below them.

## Requirements

- macOS 11+ (Apple silicon or Intel; the automatic ffmpeg download supports Apple silicon and Linux). Windows builds are possible but packaging is not wired up yet.
- Rust 1.88+ (edition 2024).

## Development

```bash
./scripts/fetch_ffmpeg.sh    # downloads static ffmpeg + ffprobe into vendor/ffmpeg/bin
cargo run --release
```

`fetch_ffmpeg.sh` can also use an existing install:

```bash
LELA_FFMPEG_DIR=/opt/homebrew/bin ./scripts/fetch_ffmpeg.sh
LELA_FFMPEG_ARCHIVE=/path/to/ffmpeg.zip ./scripts/fetch_ffmpeg.sh
```

If ffmpeg is missing at runtime, the app shows a setup dialog with a "Locate ffmpeg…" picker. It also detects ffmpeg on `PATH`, in `vendor/ffmpeg/bin`, or bundled at `Contents/Resources/bin`.

Optional environment variables:

- `LELA_CONFIG_DIR` — override the settings/presets/edit-drafts location.
- `LELA_FFMPEG_DIR` — override ffmpeg discovery.

Passing a folder or file as the first argument opens it immediately:

```bash
cargo run -- ~/Pictures/holiday
```

## Package a macOS app

```bash
./scripts/fetch_ffmpeg.sh
./scripts/package_macos.sh
open "dist/Lela File Convertor.app"
```

The script builds a release binary, stages `Contents/Resources/bin/{ffmpeg,ffprobe}`, writes `Info.plist` with the generated app icon, and ad-hoc signs the bundle (right-click → Open the first time). For distribution, set `CODESIGN_IDENTITY`, optionally `NOTARY_PROFILE`, and `MAKE_DMG=1`.

Example:

```bash
CODESIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
NOTARY_PROFILE=lela-notary MAKE_DMG=1 ./scripts/package_macos.sh
```

Regenerate the icon with `python3 scripts/make_icon.py`.

## Tests

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

The integration tests generate fixtures with the detected ffmpeg and skip cleanly if it is unavailable. They cover real image/video encodes, AVIF stills, the two-pass target-size path, theme switching, bulk/range selection, video preview decoding, persisted edit drafts, real crop/rotation and video-trim outputs, and a complete app-level batch from folder scan to finished statuses.

## ffmpeg licensing

The bundled static build includes GPL components (libx264/libx265). That is fine for personal or internal use, but redistributing the app with that build means complying with the GPL for the combined distribution. For a permissively licensed distribution, ship an LGPL ffmpeg build (VideoToolbox + libvpx/libaom, no x264/x265) or comply with the GPL. See `THIRD_PARTY_NOTICES.md`.

## Known limits

Selective “strip GPS only” EXIF editing, true wide-gamut/CMYK to sRGB conversion, and automatic silence-cut video editing are not implemented. They need an EXIF/ICC-aware library or timeline analysis that the bundled ffmpeg path does not provide reliably. The video inspector keeps a short low-resolution preview rather than loading an entire video; use “Open in player” for full playback.

## Author

**Zemichael** — [@Zemichaelmd on GitHub](https://github.com/Zemichaelmd)

Lela File Convertor is designed and maintained by Zemichael. If you use it, ship it in a product, or build on it, please credit him and keep the copyright notice intact. The in-app **About Lela** dialog (toolbar overflow menu) lists this credit too.

## Credits

This app would not exist without other people's work:

- **Rust** and **Cargo** — the language and toolchain everything here is built with. <https://www.rust-lang.org/>
- **ffmpeg / ffprobe** — every image and video encode runs through ffmpeg. <https://ffmpeg.org/>
- **egui, eframe, egui_extras** — the immediate-mode GUI by Emil Ernerfeldt and contributors that draws the entire interface. <https://github.com/emilk/egui>
- **image**, **rfd**, **serde**, **serde_json**, **walkdir**, **crossbeam-channel**, **dirs**, **log**, **env_logger** — the direct Rust dependencies.
- **Pictogrammers Material Design Icons** and the **egui_icons** crate — the icon font.
- **Martin Riedl** — the static ffmpeg builds fetched by `scripts/fetch_ffmpeg.sh`.

The full license breakdown is in [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md).

## Contributing

Bug reports, feature ideas, and pull requests are welcome. See [`CONTRIBUTING.md`](./CONTRIBUTING.md) for the development workflow and the checks that must pass.

## License

MIT — see [`LICENSE`](./LICENSE). Copyright © 2026 Zemichael ([@Zemichaelmd](https://github.com/Zemichaelmd)).

If you redistribute this app or a modified version, the MIT license requires you to include the original copyright notice and license text. Bundling ffmpeg adds its own obligations; see the ffmpeg licensing section above.

