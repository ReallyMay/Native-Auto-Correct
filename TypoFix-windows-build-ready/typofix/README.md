# TypoFix

A small autocorrect for Windows 10/11 that works in the text box you are typing in.

## Start
1. Run `typofix.exe`. Windows SmartScreen may warn because the file is unsigned
   (More info > Run anyway). Antivirus tools can also flag apps that watch the keyboard.
2. Click **Download typo list**. It fetches Wikipedia's "For machines" list.
   Until then only about 20 common fixes work.
3. Close the window. The app stays in the tray (click the icon for settings, right-click to quit).

If the download fails: open
https://en.wikipedia.org/wiki/Wikipedia:Lists_of_common_misspellings/For_machines
save the list as `typos.txt`, and put it in the data folder (**Open data folder**).

## What it does
- Fixes a misspelled word when you press space, punctuation or Enter.
  Backspace right away undoes it.
- For a word it does not know, space applies the highlighted (first) suggestion.
  Backspace right away puts your word back. Turn this off in settings if it guesses too much.
- Shows up to 3 suggestions above the cursor or chat box. Click one or tap Shift (see below).
  Words with several possible fixes are only suggested, never replaced.
- Double space types a period. Capitalizes sentences and "I".
  Adds a period when you send a message of two or more words.
  Obvious questions ("how are you") get a question mark instead. It does not add commas.

## Also
- Settings has sliders for the suggestion box's size and opacity.
- "its", "were", "well", "ill" and similar are never changed automatically. The box offers
  "it's", "we're" and so on, also just after you press space: click it or tap Shift.
- Unknown words are matched with up to 1 slip (3 letters or fewer), 2 (4 to 6) or 3 (7 or more).

## Picking a suggestion
Tap Shift on its own to use the first word. Tap again for the next one; after the last it
goes back to what you typed. In settings, choose Shift, Ctrl, Alt or None, then click the
key button and press any key (Esc = tap alone; 1, 2 or 3 = pick by number).

## Excluded apps
Terminals, code editors, password managers and Remote Desktop are skipped.
Edit the `exclude=` line in `settings.ini` in the data folder to change this.

## Privacy
Only the word being typed is held in memory. Nothing typed is saved or sent.
The only network request is the list download. Password boxes are skipped when the app
reports them to Windows; pause the app (untick Enabled) if you want to be certain.

## Limits
- Apps running as administrator are not affected unless TypoFix also runs as administrator.
- English only. Chinese/Japanese input methods are not supported.
- After clicking into the middle of text it waits for a new sentence before capitalizing.
- Some apps draw their own text boxes, so the suggestion box or capitalization may be off.

## Build from source
Install Rust from https://rustup.rs, then run `cargo build --release` in this folder.

## Data credits
`dictionary.txt` comes from SCOWL (see `DICTIONARY-LICENSE.txt`); `contractions.txt` is generated from it and `wordfreq`.
`words.txt` is derived from the `wordfreq` project (CC BY-SA 4.0).
The downloaded typo list is from Wikipedia (CC BY-SA 4.0).


## TypoFix 0.2 development updates

### Reliability and safer correction behavior
- Unknown-word fallback autocorrection now defaults to OFF. Known, unambiguous typo-list corrections remain enabled; users can opt into fallback suggestions in settings.
- The low-level hook now lets an already queued/replayed keystroke pass through instead of enqueueing it again. This addresses a replay loop that could duplicate input during a correction.
- Question classification recognizes conversational forms such as `Who's there?`, `What do you mean?`, `Where are you going?`, `Can you help?`, and `Are they coming?`.
- TypoFix now requires Windows UI Automation to identify the focused control as editable before processing keystrokes. This reduces interference with games and non-text surfaces. Custom-rendered game chat controls may not expose accessibility information and may therefore be skipped.
- Popup placement remains bounded to the active monitor work area and uses the foreground monitor DPI; the process requests per-monitor-v2 DPI awareness.

### Personal dictionary (file-based first version)
Use **Personal dictionary** in the settings window. It opens `%APPDATA%\TypoFix\personal.txt`. Add one mapping per line using `misspelling->preferred spelling`. Entries are loaded into the correction dictionary on startup/settings reactivation. The format is deduplicated by key at runtime (later lines replace earlier mappings). This initial version is manually managed; automatic learning, in-app entry management, statistics, and backup/restore UI are not yet implemented.

### Excluded applications
Use **Edit excluded apps** to open `%APPDATA%\TypoFix\settings.ini`. Add executable names to the comma-separated `exclude=` value (for example `game.exe,anticheatlauncher.exe`). The static compatibility notice is informational: compatibility with anti-cheat/protected applications is not guaranteed.

### Privacy and limitations
Keystrokes are observed locally by a Windows low-level keyboard hook so the application can process typing. The current network feature downloads the optional Wikipedia typo list; the application does not intentionally upload typed content. Password-field detection depends on Windows reporting the field correctly. For maximum safety, disable TypoFix or add the application to the exclusion list before using anti-cheat-protected software.

### Remaining requested work
The following larger features still require implementation and Windows-side testing: automatic learning from rejected corrections; full Personal Dictionary and statistics tabs (including export/import/backup/restore); emoji completion UI, positioning and shortcuts; separate emoji opacity; a dedicated visual exclusion manager; correction counters and the “You Suck at Typing” analytics tab; double-space-to-accept binding; and full multi-monitor/DPI layout testing across 720p–4K and nonstandard aspect ratios.
