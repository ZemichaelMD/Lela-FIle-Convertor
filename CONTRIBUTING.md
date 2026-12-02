# Contributing to Lela File Convertor

Thanks for taking the time to help. This project is maintained by Zemichael ([@Zemichaelmd](https://github.com/Zemichaelmd)).

## Getting set up

```bash
git clone https://github.com/ZemichaelMD/Lela-FIle-Convertor.git
cd Lela-File-Convertor
./scripts/fetch_ffmpeg.sh
cargo run --release
```

You need Rust 1.88+ (edition 2024). macOS 11+ is the primary target; Windows builds are possible but packaging is not wired up yet. If you already have ffmpeg installed you can point at it instead of downloading:

```bash
LELA_FFMPEG_DIR=/opt/homebrew/bin ./scripts/fetch_ffmpeg.sh
```

## Before you open a pull request

Run the same checks CI runs:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

The integration tests generate fixtures with the detected ffmpeg and skip cleanly when it is unavailable, so a missing ffmpeg is not a test failure — but please say whether ffmpeg was available when you tested.

## What makes a good change

- Keep edits focused. A bug fix does not need surrounding cleanup, and a small feature does not need configurability for hypothetical future use.
- Follow the existing egui design system in `src/ui`: use the palette tokens, the `widgets` helpers, and the existing dialog patterns rather than introducing new styling.
- Edits should stay non-destructive. The inspector mutates a draft; the encoder builds its filter chain from that draft.
- Never overwrite user files. Respect the existing collision checks and the reconversion guard.
- Add or update tests where behavior changes, especially around encoding, naming, and file handling.

## Reporting bugs

Please include:

- Your OS and version, and whether the app is a packaged build or `cargo run`.
- The Rust version (`rustc --version`) if you built from source.
- The `ffmpeg -version` output, or where ffmpeg was found.
- Steps to reproduce, and any error text from the activity log (the clock icon in the toolbar).

## Feature requests

Open an issue describing the workflow you want to support. The README's "Known limits" section lists things that are deliberately out of scope for now, such as GPS-only EXIF editing and automatic silence-cut editing.

## Licensing of contributions

By submitting a pull request you agree that your contribution is licensed under the project's MIT license (see [LICENSE](./LICENSE)) and that you have the right to submit it.

## Credits

Everyone who contributes deserves credit. Dependency and upstream project credits live in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md); the app itself credits Zemichael in the About dialog.
