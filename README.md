# Native Auto Correct
*DISCLAIMER: THIS PROGRAM MAY THROW A FALSE POSITIVE FOR VIRUSES. THIS IS BECAUSE IT IS NOT PROPERLY SIGNED YET. ALSO, THIS PROGRAM IS 100% VIBECODED, I LITERALLY COULD NOT TELL YOU HOW THIS THING WORKS. I GIVE AN AI COMMANDS, IT MAKES THEM HAPPEN. IF YOU HAVE AN ISSUE, TELL ME AND ILL TRY TO FIX IT. THIS PROGRAM IS ALSO OPEN SOURCE. IF YOU WANT TO MODIFY, FIX, OR PROGRESS IT FURTHER, YOU HAVE MY FULL PERMISSION, NOT THAT YOU NEED IT ANYWAY. THANK YOU FOR TRYING IT!*

**Latest release: 1.0.0** — Windows 10/11, x64.

When published, download the installer or portable ZIP from the [GitHub Releases page](https://github.com/ReallyMay/Native-Auto-Correct/releases/latest). The installer sets up Native Auto Correct for the current Windows user. The portable ZIP contains the executable and its required dictionaries and supporting files.




A lightweight, Windows-native autocorrection application written in Rust.

Native Auto Correct helps correct everyday typing locally on Windows. It includes a local spelling and autocorrection engine, suggestion popup, personal dictionary, configurable shortcuts, and optional diagnostics.

## Windows build

GitHub Actions builds a Windows x64 release executable. Open **Actions**, select **Build Native Auto Correct for Windows**, and run the workflow. Download the **Native-Auto-Correct-Windows-x64** artifact from a successful run.

The executable is `native-auto-correct.exe`. Keep it alongside the bundled dictionary and license files included in the artifact.

## Build locally

Install the stable Rust toolchain, then run from `Native-Auto-Correct`:

```powershell
cargo build --locked --release
```

## Privacy

Typing correction is processed locally on the Windows device. Optional typo-list downloading is a separate feature. Diagnostics are opt-in and do not record typed text.

## Data and licensing

Dictionary data may have terms separate from the application code. See `DICTIONARY-LICENSE.txt` for attribution and license information. Review dependency licenses before redistributing a compiled build.

VirusTotal scan results:⬇️ 

**INSTALLER:** https://www.virustotal.com/gui/file/2149171eb8214c9ab3af607bb3011464f3978e88bce9e78375bc0f8aeb24f8ad?nocache=1

**STANDALONE** 
https://www.virustotal.com/gui/file/6a2bd00e2c29b5959f715bd4ec5df3959d9c966dd3197ac078a3701ce003cbfd?nocache=1
