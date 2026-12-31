# Native Auto Correct

A small autocorrect for Windows 10/11 that works in the text box you are typing in.

## Start
1. Run `native-auto-correct.exe`. Windows SmartScreen may warn because the file is unsigned
   (More info > Run anyway). Antivirus tools can also flag apps that watch the keyboard.
2. Native Auto Correct includes a bundled set of common typing and spelling corrections immediately.
   Click **Download typo list** to add Wikipedia's larger machine-readable list.
3. Close the window. The app stays in the tray (click the icon for settings, right-click to quit).

If the download fails: open
https://en.wikipedia.org/wiki/Wikipedia:Lists_of_common_misspellings/For_machines
save the list as `typos.txt`, and put it in the data folder (**Open data folder**).

## Game safety exclusions

Native Auto Correct seeds a default exclusion list for popular PC games, including Fortnite, VALORANT, League of Legends, Counter-Strike 2, Call of Duty, Apex Legends, PUBG: Battlegrounds, Rainbow Six Siege, Escape from Tarkov, Destiny 2, Rust, DayZ, GTA V, Rocket League, and others. The list uses game executable names and is added once to the user's existing exclusions; it does not overwrite custom entries. Users can review or remove entries in the Excluded Apps manager.

Gaming Safety also checks the running process list for known anti-cheat components (including Easy Anti-Cheat, BattlEye, Riot Vanguard's user-mode service, FACEIT, EA AntiCheat, and several others). In the default focus-aware mode, when a recognized protected game is foregrounded while one of those components is detected, Native Auto Correct stops processing input, drains any in-flight replacement, and unhooks both its keyboard and mouse hooks. The hooks are restored when the user switches away from that game.

The optional **Strict Gaming Safety** setting keeps both hooks uninstalled for as long as a recognized anti-cheat process is running, including while the user is Alt-Tabbed. This is the safer choice when an anti-cheat may monitor activity outside its game window; it also means Native Auto Correct will remain unavailable in other apps until that anti-cheat exits. The regular excluded-app list remains an additional safeguard.

Detection is best-effort: anti-cheat products can change process names, use kernel drivers without a visible user-mode process, or monitor activity system-wide. Neither mode guarantees that Native Auto Correct is permitted. It is a precaution, not a guarantee against bans. Players should follow each game's current rules and fully quit Native Auto Correct if uncertain.

## Vocabulary and correction behavior

Native Auto Correct keeps different kinds of language separate:
- **Curated typing typos** (typing_typos.txt) cover high-confidence keyboard slips, duplicated or missing letters, transpositions, and frequent spelling mistakes. These are available offline.
- **Downloaded typo pairs** add the larger Wikipedia machine-readable misspelling list. Entries with multiple possible corrections remain suggestions rather than automatic replacements.
- **Slang and informal language** (slang.txt) is treated as known vocabulary so abbreviations and conversational spellings are not treated as unknown-word mistakes.
- **Grammar and real-word confusions** (for example, your/you're and their/there) are deliberately not blindly auto-corrected; the intended word depends on sentence meaning.

The curated list is intentionally limited to reasonably high-confidence mistakes. A word being informal, uncommon, or absent from a dictionary is not by itself grounds for changing it.

## What it does
- Fixes a misspelled word when you press space, punctuation or Enter.
  Backspace right away undoes it.
- For a word it does not know, space applies the highlighted (first) suggestion.
  Backspace right away puts your word back. Turn this off in settings if it guesses too much.
- Shows word and emoji suggestions near the caret. Click one or use the configured word or emoji shortcut.
  Words with several possible fixes are only suggested, never replaced.
- Double space confirms a correction that was just applied; otherwise it types a period. Capitalizes sentences and "I".
  Adds a period when you send a message of two or more words.
  Obvious questions ("how are you") get a question mark instead. It does not add commas.

## Also
- Settings has separate word-suggestion and emoji opacity sliders, a size slider, and automatic / above-caret / below-caret placement. The **Disable Windows built-in autocorrect** option switches off the per-user Windows hardware-keyboard autocorrection preference; restart open native text apps for the change to take effect.
- "its", "were", "well", "ill" and similar are never changed automatically. The box offers
  "it's", "we're" and so on, also just after you press space: click it or tap Shift.
- Unknown words are matched with up to 1 slip (3 letters or fewer), 2 (4 to 6) or 3 (7 or more).

## Picking a suggestion
Tap Shift on its own to use the first word. The shortcut balances the Shift key-up before inserting the replacement so the target app does not process the replacement while Shift is still active. Tap again for the next one; after the last it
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
- Apps running as administrator are not affected unless Native Auto Correct also runs as administrator.
- English only. Chinese/Japanese input methods are not supported.
- After clicking into the middle of text it waits for a new sentence before capitalizing.
- Some apps draw their own text boxes, so the suggestion box or capitalization may be off.

## Input and performance diagnostics (optional)

Use **Start logging (new file)** to begin a session, then **Stop logging** when finished. Each session creates two separate files in `%APPDATA%\\Native Auto Correct`:

- `diagnostics-<timestamp>-<process-id>.log` records keyboard-hook events, virtual-key/scan codes, timing, replacement lengths, injection counts, and recovery events. It never records typed text or replacement words.
- `performance-<timestamp>-<process-id>.log` records a lightweight process sample every five seconds: CPU usage, working-set memory, private bytes, page faults, and open handle count. These trends can help identify sustained memory/resource growth across a long session.

Both logs are opt-in and use a background worker so the keyboard hook never waits for disk writes. Performance samples describe Native Auto Correct itself, not total system resource usage. A rising memory trend is an investigation signal, not proof of a leak; compare sustained growth over time and account for normal caching and workload changes.

## Build from source
Install Rust from https://rustup.rs, then run `cargo build --release` in this folder.

## Data credits
`dictionary.txt` comes from SCOWL (see `DICTIONARY-LICENSE.txt`); `contractions.txt` is generated from it and `wordfreq`.
`words.txt` is derived from the `wordfreq` project (CC BY-SA 4.0). `typing_typos.txt` is a curated Native Auto Correct list. `slang.txt` is a curated list of informal vocabulary protected from unknown-word correction.
The downloaded typo list is from Wikipedia (CC BY-SA 4.0).


## Development notes

### Reliability and safer correction behavior
- Unknown-word fallback autocorrection now defaults to OFF. Known, unambiguous typo-list corrections remain enabled; users can opt into fallback suggestions in settings.
- The low-level hook now lets an already queued/replayed keystroke pass through instead of enqueueing it again. This addresses a replay loop that could duplicate input during a correction.
- Question classification recognizes conversational forms such as `Who's there?`, `What do you mean?`, `Where are you going?`, `Can you help?`, and `Are they coming?`.
- Native Auto Correct now requires Windows UI Automation to identify the focused control as editable before processing keystrokes. This reduces interference with games and non-text surfaces. Custom-rendered game chat controls may not expose accessibility information and may therefore be skipped.
- Popup placement remains bounded to the active monitor work area and uses the foreground monitor DPI; the process requests per-monitor-v2 DPI awareness.

### Personal dictionary and learning
Use **Personal dictionary** to open the in-app manager. Add or remove words, or import/export a newline-separated word list. Backspace immediately after an automatic correction rejects it; Native Auto Correct records the rejected typo/replacement pair and stops repeating it. By default, the original word is also added to the Personal Dictionary, so future typing preserves it. Turn this behavior off with **Learn words when I reject a correction** in Settings; rejected-correction avoidance remains active either way. The manager and backup/restore controls operate on the files in `%APPDATA%\\Native Auto Correct`.

### Excluded applications
Use **Edit excluded apps** for the in-app executable list. Add or remove entries such as `game.exe`, or import/export a newline-separated list. Excluded executable names are stored in `excluded_apps.txt`; Native Auto Correct also keeps the settings copy for compatibility with older installations.

### Emoji suggestions and display
Typing supported keywords such as `heart`, `love`, `fire`, `laugh`, or `rocket` can add offline emoji suggestions to the caret popup. Use the separate **Emoji shortcut** setting to choose its modifier and key; the default is Shift+Space. Separate word-suggestion and emoji opacity sliders control the popup; **Popup position** can be Automatic, Above caret, or Below caret.

### Statistics and backup
**You Suck at Typing** opens tabs for overview counters, rejected corrections, and personal vocabulary. Statistics are stored locally. **Backup / Restore** saves or restores settings, personal vocabulary, exclusions, rejected corrections, and statistics in the Native Auto Correct data folder.

### Privacy and limitations
Keystrokes are observed locally by a Windows low-level keyboard hook so the application can process typing. The current network feature downloads the optional Wikipedia typo list; the application does not intentionally upload typed content. Password-field detection depends on Windows reporting the field correctly. For maximum safety, disable Native Auto Correct or add the application to the exclusion list before using anti-cheat-protected software.

### Remaining work and testing
The first versions of learning, dictionary management, statistics, emoji suggestions, dedicated emoji shortcut, popup placement, double-space confirmation, and the visual exclusion manager are implemented. The display-placement logic has automated tests for 800×600 through 4K, negative-origin monitors, and above/below/automatic placement. Physical Windows testing is still needed across real multi-monitor and mixed-DPI setups, emoji opacity is independently adjustable, but emoji and word suggestions still share one popup position rather than separate per-type placement.
