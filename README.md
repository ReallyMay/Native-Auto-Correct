# Native Auto Correct

A lightweight, Windows-native autocorrection application written in Rust.

Native Auto Correct helps correct everyday typing locally on Windows. It includes a local spelling and autocorrection engine, suggestion popup, personal dictionary, configurable shortcuts, and optional diagnostics.

## Windows build

GitHub Actions builds a Windows x64 release executable. Open **Actions**, select **Build Native Auto Correct for Windows**, and run the workflow. Download the **Native-Auto-Correct-Windows-x64** artifact from a successful run.

The executable is `native-auto-correct.exe`. Keep it alongside the bundled dictionary and license files included in the artifact.

## Build locally

Install the stable Rust toolchain, then run from `TypoFix-windows-build-ready/typofix`:

```powershell
cargo build --locked --release
```

## Privacy

Typing correction is processed locally on the Windows device. Optional typo-list downloading is a separate feature. Diagnostics are opt-in and do not record typed text.

## Data and licensing

Dictionary data may have terms separate from the application code. See `DICTIONARY-LICENSE.txt` for attribution and license information. Review dependency licenses before redistributing a compiled build.
