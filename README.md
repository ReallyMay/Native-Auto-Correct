# TypoFix

A lightweight, Windows-native autocorrect assistant written in Rust.

TypoFix is designed to help correct everyday typing while staying out of the way. It uses a local dictionary and a small Windows interface; its keyboard and text-control integration is implemented with the Windows API.

> **Project status:** the source package is being prepared for its first automated Windows build. The repository currently contains the build workflow and project documentation; the Rust source and dictionary files still need to be added before a release executable can be produced.

## Highlights

- Local spelling and autocorrection engine.
- Windows-native keyboard and popup integration.
- Personal dictionary support through a local text file.
- Application exclusions configurable in the settings file.
- DPI-aware popup sizing for different Windows display scales.
- No account or cloud service is required for normal correction.

## Repository layout

Once the source package is added, the repository will have this structure:

```text
.
├── .github/workflows/Build-windows.yml
├── src/
│   ├── main.rs
│   ├── engine.rs
│   ├── focus.rs
│   └── win.rs
├── Cargo.toml
├── Cargo.lock
├── dictionary.txt
├── words.txt
├── contractions.txt
├── slang.txt
├── DICTIONARY-LICENSE.txt
└── README.md
```

## Build on Windows

The GitHub Actions workflow builds a release executable on a Windows runner.

1. Add the TypoFix source files and dictionary data to the repository root (the layout above).
2. Open **Actions** in the GitHub repository.
3. Select **Build TypoFix for Windows**.
4. Choose **Run workflow**.
5. When the run succeeds, open its summary and download the **TypoFix-Windows-x64** artifact.

The artifact contains `typofix.exe` and the accompanying dictionary and license files.

### Build locally

Install the stable Rust toolchain, then run:

```powershell
cargo build --locked --release
```

The executable is written to `target/release/typofix.exe`.

## Privacy

TypoFix processes typed text locally on the Windows device. The application needs keyboard and focused-control access to provide autocorrection. Optional dictionary downloads, if enabled in a future build, are separate from normal local correction.

Because the application observes keyboard input, review the source code and Windows permissions before using it. Avoid enabling it in applications where keyboard hooks or overlays are prohibited, including some games and anti-cheat protected software.

## Personal dictionary

The application supports a per-user personal dictionary file under:

```text
%APPDATA%\TypoFix\personal.txt
```

Entries can be plain words or correction mappings in the form:

```text
teh->the
```

## License

Dictionary data may have terms separate from the application code. See [DICTIONARY-LICENSE.txt](DICTIONARY-LICENSE.txt) for the dictionary attribution and license information. Check individual dependency licenses before redistributing a compiled build.
