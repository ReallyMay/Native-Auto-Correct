//! Windows glue: keyboard and mouse hooks, settings window, tray icon, suggestion box.
use crate::engine::{Action, Dictionary, Engine};
use crate::focus;
use crate::profile::{self, Profile};
use crate::emoji;
use crate::layout;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::os::windows::ffi::OsStrExt;
use std::io::Write;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::core::{w, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const OURS: usize = 0x5459_5046; // marks keystrokes we generate ourselves
const REPLAY: usize = OURS + 1; // a key we held back and are typing again
const REPLAY_PICK: usize = OURS + 3; // a deferred suggestion shortcut; preserve its key identity
const DONE: usize = OURS + 2; // marks the end of a correction
const WM_TRAY: u32 = WM_APP + 1;
static APP_ICON_HANDLE: AtomicIsize = AtomicIsize::new(0);
const WM_REFRESH: u32 = WM_APP + 2;
const WM_DOWNLOADED: u32 = WM_APP + 3;
const ID_DOWNLOAD: usize = 100;
const ID_FILE: usize = 101;
const ID_SHOW: usize = 102;
const ID_QUIT: usize = 103;
const ID_PERSONAL: usize = 104;
const ID_EXCLUSIONS: usize = 105;
const ID_STATS: usize = 106;
const ID_BACKUP: usize = 107;
const ID_LOG_FILE: usize = 108;
const ID_DIAGNOSTICS: usize = 109;
const ID_STOP_DIAGNOSTICS: usize = 110;
const ID_BACKUP_CREATE: usize = 111;
const ID_BACKUP_RESTORE: usize = 112;
const ID_BROWSING_ENABLED: usize = 113;
const ID_STARTUP_ENABLED: usize = 114;
const ID_MANAGER_ENTRY: usize = 201;
const ID_MANAGER_PATH: usize = 202;
const ID_MANAGER_LIST: usize = 203;
const ID_MANAGER_ADD: usize = 204;
const ID_MANAGER_REMOVE: usize = 205;
const ID_MANAGER_IMPORT: usize = 206;
const ID_MANAGER_EXPORT: usize = 207;
const ID_MANAGER_CLOSE: usize = 208;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_ADDSTRING: u32 = 0x0180;
const LB_GETCURSEL: u32 = 0x0188;
const LB_GETTEXT: u32 = 0x0189;
const HEIGHT: i32 = 40; // suggestion bar, before DPI scaling
// settings key, label, lowest, highest
const SLIDERS: [(&str, &str, i32, i32); 3] = [
    ("box_size", "Box size", 80, 170),
    ("box_opacity", "Word suggestion opacity", 50, 100),
    ("emoji_opacity", "Emoji opacity", 50, 100),
];
const ID_MODIFIER: usize = 30;
const ID_KEY: usize = 31;
const ID_EMOJI_MODIFIER: usize = 32;
const ID_EMOJI_KEY: usize = 33;
const ID_POSITION: usize = 34;
const ID_ACCEPT_MODIFIER: usize = 35;
const ID_ACCEPT_KEY: usize = 36;
const ID_SUGGESTION_KEY_1: usize = 37;
const ID_SUGGESTION_KEY_2: usize = 38;
const ID_SUGGESTION_KEY_3: usize = 39;
const CB_ADD: u32 = 0x143;
const CB_GET: u32 = 0x147;
const CB_SET: u32 = 0x14E;
const MODIFIERS: [&str; 4] = ["Shift", "Ctrl", "Alt", "None"];
const NO_MODIFIER: usize = 3;
const TAP: u16 = 0; // "key" meaning: just tap the modifier
static NUMBERED: AtomicBool = AtomicBool::new(false);
const TB_GETPOS: u32 = WM_USER;
const TB_SETPOS: u32 = WM_USER + 5;
const TB_SETRANGE: u32 = WM_USER + 6;
static BAR_SIZE: AtomicI32 = AtomicI32::new(100);
static POPUP_POSITION: AtomicI32 = AtomicI32::new(0);
static KEYBOARD_HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
static HOOK_INSTANCE: AtomicIsize = AtomicIsize::new(0);

const KNOWN_ANTICHEAT_PROCESSES: &[&str] = &[
    "easyanticheat.exe", "easyanticheat_eos.exe", "beservice.exe",
    "beservice_x64.exe", "vgc.exe", "faceitservice.exe", "faceitac.exe",
    "eaanticheat.gameservice.exe", "eaanticheat.user.exe",
    "xigncode3.exe", "xhunter1.exe", "pnkbstrA.exe", "pnkbstrB.exe",
];

const CHECKS: [(&str, &str); 11] = [
    ("enabled", "Enabled"),
    ("autocorrect", "Replace misspelled words"),
    ("suggestions", "Show suggestions"),
    ("punctuation", "Auto punctuation"),
    ("double_space_period", "Double space = period"),
    ("capitalization", "Auto capitalization"),
    ("period_on_send", "Add a period when I send a message"),
    ("fallback", "Use the top suggestion for unknown words"),
    ("learn_rejected_words", "Learn words when I reject a correction"),
    ("disable_native_autocorrect", "Disable Windows built-in autocorrect"),
    ("strict_anticheat", "Strict Gaming Safety: stay suspended while anti-cheat runs"),
];

const DEFAULT_EXCLUDE: &str = "windowsterminal.exe,cmd.exe,powershell.exe,pwsh.exe,conhost.exe,code.exe,devenv.exe,keepass.exe,keepassxc.exe,1password.exe,bitwarden.exe,mstsc.exe";

// Popular PC games with third-party or publisher anti-cheat. These are executable
// names (not process-wide anti-cheat services), so Native Auto Correct stops hooking input only
// while one of these game windows is foreground. Seeded once to preserve user edits.
const DEFAULT_GAME_EXCLUDE: &str = "FortniteClient-Win64-Shipping.exe,VALORANT-Win64-Shipping.exe,League of Legends.exe,LeagueClient.exe,cs2.exe,r5apex.exe,cod.exe,TslGame.exe,RainbowSix.exe,EscapeFromTarkov.exe,Destiny2.exe,Overwatch.exe,RocketLeague.exe,RustClient.exe,DayZ_x64.exe,arma3_x64.exe,GTA5.exe,GTA5_Enhanced.exe,WarThunder.exe,DeadByDaylight-Win64-Shipping.exe,Helldivers2.exe,Discovery.exe,DeltaForceClient-Win64-Shipping.exe,MarvelRivals.exe,RobloxPlayerBeta.exe,Warframe.x64.exe,Wow.exe,Diablo IV.exe,Deadlock.exe,SCUM.exe,SquadGame.exe,HuntGame.exe,Insurgency.exe,HellLetLoose.exe,Unturned.exe,ARK.exe,TheFirstDescendant.exe,Paladins.exe,Smite.exe,ForHonor.exe,TheDivision2.exe,eldenring.exe";

struct App {
    engine: Engine,
    dict: Dictionary,
    checks: [bool; 11],
    sliders: [i32; 3],
    tracks: [HWND; 3],
    modifier: usize,
    accept_key: u16,
    browsing_enabled: bool,
    suggestion_keys: [u16; 3],
    suggestion_buttons: [HWND; 3],
    suggestion_capturing: Option<usize>,
    combo: HWND,
    key_button: HWND,
    capturing: bool, // waiting for the user to press their new key
    emoji_modifier: usize,
    emoji_accept_key: u16,
    emoji_combo: HWND,
    emoji_key_button: HWND,
    emoji_capturing: bool,
    position_combo: HWND,
    popup_position: usize,
    accept_modifier: usize,
    accept_accept_key: u16,
    accept_combo: HWND,
    accept_button: HWND,
    accept_capturing: bool,
    tap: Option<Instant>,
    release: bool, // the next thing sent must first let go of modifiers
    highlighted: Option<usize>, // highlighted suggestion; text is not changed until accepted
    exclude: Vec<String>,
    window: HWND,
    popup: HWND,
    status: HWND,
    boxes: [HWND; 11],
    browsing_box: HWND,
    startup_box: HWND,
    run_at_startup: bool,
    suggestions: Vec<String>,
    last_fg: HWND,
    excluded_now: bool,
    in_flight: u32, // corrections sent but not yet delivered
    replays: u32,   // held-back keys not yet delivered
    swallowed_keys: HashSet<u16>, // keydowns consumed by Native Auto Correct; consume their matching keyups too
    since: Instant,
    profile: Profile,
    diagnostics: bool,
    foreground_process: String,
    anti_cheat_active: bool,
    anti_cheat_scan_at: Option<Instant>,
    gaming_suspended: bool,
}

// Opt-in diagnostics are written off the keyboard-hook thread. Only virtual-key codes,
// event types and replacement lengths are recorded; typed text is never logged.
enum DiagnosticMessage { Start(PathBuf), Line(String), Stop, PerformanceStart(PathBuf), PerformanceStop }

static DIAGNOSTICS: OnceLock<Option<SyncSender<DiagnosticMessage>>> = OnceLock::new();
static DIAGNOSTICS_ENABLED: AtomicBool = AtomicBool::new(false);

fn filetime_value(value: FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

// Samples are intentionally taken on the diagnostics worker, never on the keyboard hook.
// CPU is normalized to total machine capacity (100% = all logical processors fully busy).
fn performance_sample(previous: &mut Option<(u64, u64)>) -> Option<String> {
    unsafe {
        let process = GetCurrentProcess();
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user).ok()?;

        let mut idle = FILETIME::default();
        let mut system_kernel = FILETIME::default();
        let mut system_user = FILETIME::default();
        GetSystemTimes(Some(&mut idle), Some(&mut system_kernel), Some(&mut system_user)).ok()?;

        let process_total = filetime_value(kernel).saturating_add(filetime_value(user));
        let system_total = filetime_value(system_kernel).saturating_add(filetime_value(system_user));
        let cpu = previous.take().and_then(|(old_process, old_system)| {
            let process_delta = process_total.saturating_sub(old_process);
            let system_delta = system_total.saturating_sub(old_system);
            (system_delta > 0).then_some(process_delta as f64 * 100.0 / system_delta as f64)
        });
        *previous = Some((process_total, system_total));

        let mut memory = windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS_EX::default();
        let memory_ok = windows::Win32::System::ProcessStatus::K32GetProcessMemoryInfo(
            process,
            &mut memory as *mut _ as *mut windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS,
            std::mem::size_of_val(&memory) as u32,
        ).as_bool();

        let mut handles = 0u32;
        let handles_ok = GetProcessHandleCount(process, &mut handles).is_ok();
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();

        Some(format!(
            "{stamp} cpu_percent={} working_set_mb={} private_bytes_mb={} page_faults={} handles={}",
            cpu.map(|v| format!("{v:.2}")).unwrap_or_else(|| "warming_up".into()),
            if memory_ok { format!("{:.2}", memory.WorkingSetSize as f64 / 1_048_576.0) } else { "unavailable".into() },
            if memory_ok { format!("{:.2}", memory.PrivateUsage as f64 / 1_048_576.0) } else { "unavailable".into() },
            if memory_ok { memory.PageFaultCount.to_string() } else { "unavailable".into() },
            if handles_ok { handles.to_string() } else { "unavailable".into() },
        ))
    }
}

fn diagnostics_sender() -> Option<&'static SyncSender<DiagnosticMessage>> {
    DIAGNOSTICS.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<DiagnosticMessage>(512);
        thread::Builder::new().name("native_auto_correct-diagnostics".into()).spawn(move || {
            let mut file: Option<std::fs::File> = None;
            let mut performance_file: Option<std::fs::File> = None;
            let mut previous_cpu: Option<(u64, u64)> = None;
            let mut next_sample = Instant::now() + Duration::from_secs(5);
            loop {
                let wait = next_sample.saturating_duration_since(Instant::now());
                match rx.recv_timeout(wait) {
                    Ok(message) => {
                        match message {
                            DiagnosticMessage::Start(path) => {
                                if let Some(mut previous) = file.take() { let _ = previous.flush(); }
                                file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).ok();
                            }
                            DiagnosticMessage::Line(line) => {
                                if let Some(active) = file.as_mut() { let _ = writeln!(active, "{line}"); }
                            }
                            DiagnosticMessage::Stop => {
                                if let Some(mut active) = file.take() { let _ = active.flush(); }
                            }
                            DiagnosticMessage::PerformanceStart(path) => {
                                if let Some(mut previous) = performance_file.take() { let _ = previous.flush(); }
                                performance_file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).ok();
                                previous_cpu = None;
                                next_sample = Instant::now() + Duration::from_secs(5);
                                if let Some(active) = performance_file.as_mut() {
                                    let _ = writeln!(active, "# timestamp_ms cpu_percent working_set_mb private_bytes_mb page_faults handles");
                                }
                            }
                            DiagnosticMessage::PerformanceStop => {
                                if let Some(mut active) = performance_file.take() { let _ = active.flush(); }
                                previous_cpu = None;
                            }
                        }
                        if Instant::now() >= next_sample {
                            if let Some(active) = performance_file.as_mut() {
                                if let Some(sample) = performance_sample(&mut previous_cpu) {
                                    let _ = writeln!(active, "{sample}");
                                }
                            }
                            next_sample = Instant::now() + Duration::from_secs(5);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(active) = performance_file.as_mut() {
                            if let Some(sample) = performance_sample(&mut previous_cpu) {
                                let _ = writeln!(active, "{sample}");
                            }
                        }
                        next_sample = Instant::now() + Duration::from_secs(5);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }).ok()?;
        Some(tx)
    }).as_ref()
}

fn start_diagnostics() {
    let Some(sender) = diagnostics_sender() else { return; };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let pid = std::process::id();
    let mut path = data_dir().join(format!("diagnostics-{stamp}-{pid}.log"));
    let mut suffix = 1u32;
    while path.exists() {
        path = data_dir().join(format!("diagnostics-{stamp}-{pid}-{suffix}.log"));
        suffix += 1;
    }
    let mut performance_path = data_dir().join(format!("performance-{stamp}-{pid}.log"));
    suffix = 1;
    while performance_path.exists() {
        performance_path = data_dir().join(format!("performance-{stamp}-{pid}-{suffix}.log"));
        suffix += 1;
    }
    if sender.send(DiagnosticMessage::Start(path)).is_ok()
        && sender.send(DiagnosticMessage::PerformanceStart(performance_path)).is_ok()
    {
        DIAGNOSTICS_ENABLED.store(true, Ordering::Relaxed);
    }
}

fn stop_diagnostics() {
    DIAGNOSTICS_ENABLED.store(false, Ordering::Relaxed);
    if let Some(sender) = diagnostics_sender() {
        let _ = sender.send(DiagnosticMessage::Stop);
        let _ = sender.send(DiagnosticMessage::PerformanceStop);
    }
}

fn diagnostic(event: impl Into<String>) {
    if !DIAGNOSTICS_ENABLED.load(Ordering::Relaxed) { return; }
    if let Some(sender) = diagnostics_sender() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let line = format!("{stamp} {}", event.into());
        match sender.try_send(DiagnosticMessage::Line(line)) {
            Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

// Kept apart from `App` so painting never depends on it being free.
#[derive(Default)]
struct Shown {
    words: Vec<String>,
    edges: Vec<(i32, i32)>,  // left and right of each word's cell
    chosen: Option<usize>,   // the one that space will apply
}
thread_local!(static SHOWN: RefCell<Shown> = RefCell::new(Shown::default()));
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

#[derive(Clone, Copy, PartialEq, Eq)]
enum ManagerKind { PersonalWords, ExcludedApps }

struct ManagerUi {
    kind: ManagerKind,
    window: HWND,
    list: HWND,
    entry: HWND,
    path: HWND,
}

thread_local!(static MANAGER: RefCell<Option<ManagerUi>> = const { RefCell::new(None) });

struct StatsUi { window: HWND, tab: HWND, content: HWND }
thread_local!(static STATS_UI: RefCell<Option<StatsUi>> = const { RefCell::new(None) });

struct SettingsUi { tab: HWND, pages: [Vec<HWND>; 5], tooltip_text: Vec<Box<[u16]>>, base_client_width: i32, child_layout: Vec<(HWND, RECT)> }
thread_local!(static SETTINGS_UI: RefCell<Option<SettingsUi>> = const { RefCell::new(None) });

unsafe fn attach_tooltip(tooltip: HWND, owner: HWND, target: HWND, text: &str, storage: &mut Vec<Box<[u16]>>) {
    if target.0.is_null() { return; }
    let mut wide = text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<_>>().into_boxed_slice();
    let mut info = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TOOLTIP_FLAGS(TTF_IDISHWND | TTF_SUBCLASS),
        hwnd: owner,
        uId: target.0 as usize,
        rect: RECT::default(),
        hinst: HINSTANCE::default(),
        lpszText: PWSTR(wide.as_mut_ptr()),
        lParam: LPARAM(0),
        lpReserved: std::ptr::null_mut(),
    };
    // Let the common-controls tooltip subclass the actual child HWND. TTF_TRANSPARENT
    // is intentionally omitted: it can interfere with hover tracking on some controls.
    let added = SendMessageW(tooltip, TTM_ADDTOOLW, WPARAM(0), LPARAM((&mut info as *mut TTTOOLINFOW) as isize));
    if added.0 != 0 {
        storage.push(wide);
    }
}

fn show_settings_page(index: usize) {
    SETTINGS_UI.with(|state| {
        if let Some(ui) = state.borrow().as_ref() {
            for (page, controls) in ui.pages.iter().enumerate() {
                for control in controls {
                    unsafe { let _ = ShowWindow(*control, if page == index { SW_SHOW } else { SW_HIDE }); }
                }
            }
        }
    });
}

#[repr(C)]
struct NativeTabItem {
    mask: u32,
    state: u32,
    state_mask: u32,
    text: PWSTR,
    text_max: i32,
    image: i32,
    param: LPARAM,
}

#[repr(C)]
struct NativeNotifyHeader { hwnd_from: HWND, id_from: usize, code: i32 }
const TCM_INSERTITEMW: u32 = 0x133E;
const TCM_GETCURSEL: u32 = 0x130B;
const TCN_SELCHANGE: i32 = -551;
const TTM_ADDTOOLW: u32 = WM_USER + 50;
const TTM_SETDELAYTIME: u32 = WM_USER + 3;
const TTM_SETMAXTIPWIDTH: u32 = WM_USER + 24;
const TTF_IDISHWND: u32 = 0x0001;
const TTF_SUBCLASS: u32 = 0x0010;

/// Returns `None` if the app is not ready or already borrowed (re-entrant message).
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe fn remove_input_hooks() {
    let keyboard = KEYBOARD_HOOK_HANDLE.swap(0, Ordering::SeqCst);
    if keyboard != 0 { let _ = UnhookWindowsHookEx(HHOOK(keyboard as *mut _)); }
    let mouse = MOUSE_HOOK_HANDLE.swap(0, Ordering::SeqCst);
    if mouse != 0 { let _ = UnhookWindowsHookEx(HHOOK(mouse as *mut _)); }
}

unsafe fn install_input_hooks() -> bool {
    let instance = HINSTANCE(HOOK_INSTANCE.load(Ordering::Relaxed) as *mut _);
    if KEYBOARD_HOOK_HANDLE.load(Ordering::SeqCst) == 0 {
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), instance, 0) else { return false; };
        KEYBOARD_HOOK_HANDLE.store(hook.0 as isize, Ordering::SeqCst);
    }
    if MOUSE_HOOK_HANDLE.load(Ordering::SeqCst) == 0 {
        let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), instance, 0) else {
            remove_input_hooks();
            return false;
        };
        MOUSE_HOOK_HANDLE.store(hook.0 as isize, Ordering::SeqCst);
    }
    true
}

fn is_known_anticheat_process(name: &str) -> bool {
    KNOWN_ANTICHEAT_PROCESSES.iter().any(|candidate| name.eq_ignore_ascii_case(candidate))
}

fn anti_cheat_process_running() -> bool {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return true; // Fail closed if process enumeration is unavailable.
        };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_ascii_lowercase();
                if is_known_anticheat_process(&name) {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() { break; }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

fn data_dir() -> PathBuf {
    let dir = profile::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn load_dictionary() -> Dictionary {
    let typos = std::fs::read_to_string(data_dir().join("typos.txt")).unwrap_or_default();
    let personal = std::fs::read_to_string(data_dir().join("personal.txt")).unwrap_or_default();
    let profile = Profile::open(data_dir());
    let rejected = profile.rejected_text().lines().map(str::to_string).collect::<Vec<_>>();
    Dictionary::new(&format!("{typos}\n{personal}"), include_str!("../words.txt"))
        .with_language(include_str!("../contractions.txt"), include_str!("../dictionary.txt"))
        .with_profile(profile.personal_words.into_iter().collect::<Vec<_>>(), rejected)
}

impl App {
    fn load_settings(&mut self) {
        let text = std::fs::read_to_string(data_dir().join("settings.ini")).unwrap_or_default();
        let mut exclude = DEFAULT_EXCLUDE.to_string();
        self.diagnostics = false;
        let mut saw_double_space_setting = false;
        let mut legacy_punctuation_value = true;
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            if k.trim() == "diagnostics" {
                self.diagnostics = v.trim() == "1";
            } else if k.trim() == "exclude" {
                exclude = v.to_string();
            } else if let Some(i) = CHECKS.iter().position(|c| c.0 == k.trim()) {
                self.checks[i] = v.trim() == "1";
                if i == 3 { legacy_punctuation_value = self.checks[i]; }
                if i == 4 { saw_double_space_setting = true; }
            } else if k.trim() == "run_at_startup" {
                self.run_at_startup = v.trim() == "1";
            } else if k.trim() == "suggestion_browsing" {
                self.browsing_enabled = v.trim() == "1";
            } else if k.trim() == "accept_mod" {
                self.modifier = MODIFIERS.iter().position(|m| m.eq_ignore_ascii_case(v.trim())).unwrap_or(0);
            } else if let Some(index) = ["suggestion_key_1", "suggestion_key_2", "suggestion_key_3"].iter().position(|name| *name == k.trim()) {
                self.suggestion_keys[index] = v.trim().parse().unwrap_or((b'1' + index as u8) as u16);
            } else if k.trim() == "emoji_mod" {
                self.emoji_modifier = MODIFIERS.iter().position(|m| m.eq_ignore_ascii_case(v.trim())).unwrap_or(0);
            } else if k.trim() == "emoji_key" {
                self.emoji_accept_key = v.trim().parse().unwrap_or(VK_SPACE.0);
            } else if k.trim() == "suggest_accept_mod" {
                self.accept_modifier = MODIFIERS.iter().position(|m| m.eq_ignore_ascii_case(v.trim())).unwrap_or(NO_MODIFIER);
            } else if k.trim() == "suggest_accept_key" {
                self.accept_accept_key = v.trim().parse().unwrap_or(VK_RETURN.0);
            } else if k.trim() == "popup_position" {
                self.popup_position = v.trim().parse().unwrap_or(0).min(2);
            } else if let Some(i) = SLIDERS.iter().position(|c| c.0 == k.trim()) {
                let value = v.trim().parse().unwrap_or(100);
                self.sliders[i] = value.clamp(SLIDERS[i].2, SLIDERS[i].3);
            }
        }
        if !saw_double_space_setting { self.checks[4] = legacy_punctuation_value; }
        let exclusion_path = data_dir().join("excluded_apps.txt");
        if exclusion_path.exists() {
            exclude = std::fs::read_to_string(&exclusion_path).unwrap_or(exclude);
        }
        // One-time migration: add the curated game safeguards to existing installs
        // without overwriting custom exclusions. The marker also means users can
        // subsequently remove any default entry from the Excluded Apps manager.
        let seed_marker = data_dir().join("game_exclusions_seeded_v1");
        if !seed_marker.exists() {
            let mut names = exclude.lines().flat_map(|line| line.split(','))
                .map(|s| s.trim().trim_matches('"').to_lowercase())
                .filter(|s| !s.is_empty() && !s.starts_with('#'))
                .collect::<Vec<_>>();
            for name in DEFAULT_GAME_EXCLUDE.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                let name = name.to_lowercase();
                if !names.contains(&name) { names.push(name); }
            }
            exclude = names.join("\n");
            let _ = std::fs::write(&exclusion_path, format!("# One executable name per line. Remove entries in Native Auto Correct settings if desired.\n{}\n", exclude));
            let _ = std::fs::write(seed_marker, "1");
        }
        self.exclude = exclude.lines().flat_map(|line| line.split(',')).map(|s| s.trim().trim_matches('"').to_lowercase()).filter(|s| !s.is_empty() && !s.starts_with('#')).collect();
        self.last_fg = HWND::default();
        self.apply();
        if self.checks[9] { let _ = set_native_autocorrect(true); }
    }

    fn save_settings(&self) {
        let mut out = String::new();
        for (i, c) in CHECKS.iter().enumerate() {
            out += &format!("{}={}\n", c.0, u8::from(self.checks[i]));
        }
        for (i, c) in SLIDERS.iter().enumerate() {
            out += &format!("{}={}\n", c.0, self.sliders[i]);
        }
        out += &format!("suggestion_browsing={}\naccept_mod={}\nsuggestion_key_1={}\nsuggestion_key_2={}\nsuggestion_key_3={}\n", u8::from(self.browsing_enabled), MODIFIERS[self.modifier], self.suggestion_keys[0], self.suggestion_keys[1], self.suggestion_keys[2]);
        out += &format!("emoji_mod={}\nemoji_key={}\npopup_position={}\n", MODIFIERS[self.emoji_modifier], self.emoji_accept_key, self.popup_position);
        out += &format!("suggest_accept_mod={}\nsuggest_accept_key={}\n", MODIFIERS[self.accept_modifier], self.accept_accept_key);
        out += &format!("diagnostics={}\nrun_at_startup={}\n", u8::from(self.diagnostics), u8::from(self.run_at_startup));
        out += &format!("exclude={}\n", self.exclude.join(","));
        let dir = data_dir();
        let _ = std::fs::write(dir.join("settings.ini"), out);
        let _ = std::fs::write(dir.join("excluded_apps.txt"), format!("# One executable name per line, e.g. game.exe\n{}\n", self.exclude.join("\n")));
    }

    fn bindings_conflict(&self) -> bool {
        // Warn if a suggestion-selection binding conflicts with acceptance.
        self.modifier == self.accept_modifier && self.suggestion_keys.contains(&self.accept_accept_key)
    }

    fn apply(&mut self) {
        let o = &mut self.engine.opts;
        [o.autocorrect, o.punctuation, o.double_space_period, o.capitalization, o.period_on_enter, o.fallback] =
            [self.checks[1], self.checks[3], self.checks[4], self.checks[5], self.checks[6], self.checks[7]];
        for (i, b) in self.boxes.iter().enumerate() {
            unsafe { SendMessageW(*b, BM_SETCHECK, WPARAM(usize::from(self.checks[i])), LPARAM(0)) };
        }
        unsafe {
            SendMessageW(self.browsing_box, BM_SETCHECK, WPARAM(usize::from(self.browsing_enabled)), LPARAM(0));
            SendMessageW(self.startup_box, BM_SETCHECK, WPARAM(usize::from(self.run_at_startup)), LPARAM(0));
        }
        for (i, t) in self.tracks.iter().enumerate() {
            unsafe { SendMessageW(*t, TB_SETPOS, WPARAM(1), LPARAM(self.sliders[i] as isize)) };
        }
        self.style_popup();
        NUMBERED.store(false, Ordering::Relaxed);
        unsafe {
            SendMessageW(self.combo, CB_SET, WPARAM(self.modifier), LPARAM(0));
            for (i, button) in self.suggestion_buttons.iter().enumerate() {
                // Keep each control identifiable; the assigned key is shown in
                // the status line while rebinding rather than replacing its label.
                let label = if self.suggestion_capturing == Some(i) {
                    format!("Press key {}", i + 1)
                } else {
                    format!("Suggestion {}", i + 1)
                };
                let _ = SetWindowTextW(*button, &HSTRING::from(label));
                let _ = EnableWindow(*button, self.browsing_enabled);
            }
            let _ = EnableWindow(self.combo, self.browsing_enabled);
            let _ = EnableWindow(self.accept_button, self.browsing_enabled);
            SendMessageW(self.emoji_combo, CB_SET, WPARAM(self.emoji_modifier), LPARAM(0));
            SendMessageW(self.position_combo, CB_SET, WPARAM(self.popup_position), LPARAM(0));
            SendMessageW(self.accept_combo, CB_SET, WPARAM(self.accept_modifier), LPARAM(0));
            let emoji_label = if self.emoji_capturing { "Press emoji key".into() } else { key_name(self.emoji_accept_key) };
            let accept_label = if self.accept_capturing { "Press accept key".into() } else { key_name(self.accept_accept_key) };
            let _ = SetWindowTextW(self.emoji_key_button, &HSTRING::from(emoji_label));
            let _ = SetWindowTextW(self.accept_button, &HSTRING::from(accept_label));
            if self.bindings_conflict() {
                let _ = SetWindowTextW(self.status, w!("Warning: browsing and acceptance use the same shortcut. Change one binding."));
            } else {
                let _ = SetWindowTextW(self.status, w!(""));
            }
        }
    }

    fn lose_track(&mut self) {
        self.engine.reset();
        self.hide_popup();
        focus::invalidate();
    }

    fn hide_popup(&mut self) {
        self.suggestions.clear();
        self.highlighted = None;
        unsafe {
            let _ = ShowWindow(self.popup, SW_HIDE);
        }
    }

    /// Applies a suggestion only after an explicit acceptance action.
    fn choose(&mut self, i: usize) -> Option<Action> {
        let anchor = focus::safe_anchor()?;
        if self.suggestions.is_empty() || unsafe { GetForegroundWindow() } != self.last_fg {
            return None;
        }
        self.engine.hold = false;
        let action = self.engine.accept(self.suggestions.get(i)?);
        if action == Action::Pass {
            return None;
        }
        let emoji_pick = self.suggestions.get(i).is_some_and(|s| !s.chars().any(char::is_alphabetic));
        if emoji_pick { self.profile.record_emoji(); } else { self.profile.record_correction(true); }
        self.hide_popup();
        Some(action)
    }

    /// Watches for the modifier being tapped on its own. Returns true to swallow the release.
    fn modifier_event(&mut self, vk: VIRTUAL_KEY, down: bool) -> (Option<Action>, bool) {
        let mine = match self.modifier {
            0 => [VK_LSHIFT, VK_RSHIFT].contains(&vk),
            1 => [VK_LCONTROL, VK_RCONTROL].contains(&vk),
            2 => [VK_LMENU, VK_RMENU].contains(&vk),
            _ => false,
        };
        if !self.browsing_enabled || !mine {
            self.tap = None;
        } else if down {
            // key repeat must not restart the clock
            let others = held().iter().enumerate().any(|(i, &h)| h && i != self.modifier);
            if self.tap.is_none() && !others {
                self.tap = Some(Instant::now());
            }
        } else if self.tap.take().is_some_and(|t| t.elapsed() < Duration::from_millis(350)) {
            // Browsing suggestions changes only the visual highlight. The target
            // text is untouched until Space, a configured pick key, or a click.
            if !self.suggestions.is_empty() {
                self.highlighted = Some(self.highlighted.map_or(0, |i| (i + 1) % self.suggestions.len()));
                if let Some(anchor) = focus::safe_anchor() {
                    unsafe { show_bar(self.popup, &self.suggestions, self.highlighted, anchor) };
                }
            }
            return (None, false);
        }
        (None, false)
    }

    /// Captures one of the three direct suggestion-selection keys.
    fn capture_suggestion(&mut self, index: usize, vk: VIRTUAL_KEY) {
        self.suggestion_capturing = None;
        if index < 3 {
            self.suggestion_keys[index] = if vk == VK_ESCAPE { (b'1' + index as u8) as u16 } else { vk.0 };
        }
        self.apply();
        self.save_settings();
        unsafe {
            let message = if index < 3 {
                format!("Suggestion {} is now bound to {}.", index + 1, key_name(self.suggestion_keys[index]))
            } else {
                "Suggestion key saved.".to_string()
            };
            let _ = SetWindowTextW(self.status, &HSTRING::from(message));
        }
    }

    fn capture_accept(&mut self, vk: VIRTUAL_KEY) {
        self.accept_capturing = false;
        self.accept_accept_key = if vk == VK_ESCAPE { VK_RETURN.0 } else { vk.0 };
        self.apply();
        self.save_settings();
        unsafe { let _ = SetWindowTextW(self.status, w!("Suggestion acceptance key saved.")); }
    }

    fn capture_emoji(&mut self, vk: VIRTUAL_KEY) {
        self.emoji_capturing = false;
        self.emoji_accept_key = if vk == VK_ESCAPE { VK_SPACE.0 } else { vk.0 };
        self.apply();
        self.save_settings();
        unsafe { let _ = SetWindowTextW(self.status, w!("Emoji shortcut saved.")); }
    }

    /// Notices window switches, anti-cheat processes, and protected game focus.
    fn check_foreground(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        if fg != self.last_fg {
            self.last_fg = fg;
            self.lose_track();
            self.foreground_process = process_name(fg);
            self.excluded_now = fg == self.window
                || self.foreground_process.is_empty()
                || self.exclude.contains(&self.foreground_process);
        }

        if self.anti_cheat_scan_at.map_or(true, |last| last.elapsed() >= Duration::from_secs(1)) {
            self.anti_cheat_active = anti_cheat_process_running();
            self.anti_cheat_scan_at = Some(Instant::now());
        }

        let protected_game_focused = DEFAULT_GAME_EXCLUDE.split(',')
            .any(|name| name.eq_ignore_ascii_case(&self.foreground_process));
        // Strict mode is optional: it stays unhooked for the entire anti-cheat
        // session. Focus-aware mode (the default) suspends only in known games.
        let should_suspend = self.anti_cheat_active && (protected_game_focused || self.checks[10]);

        if should_suspend {
            if !self.gaming_suspended {
                self.gaming_suspended = true;
                self.lose_track();
                unsafe { let _ = SetWindowTextW(self.status, w!("Gaming Safety: suspending input hooks for a protected game.")); }
            }
            // Recover stale completion counters if Windows dropped a marker, then
            // drain any remaining paired key releases before unhooking.
            if self.in_flight != 0 && self.since.elapsed() > Duration::from_millis(750) {
                diagnostic(format!("gaming_suspend_watchdog in_flight={} replays={}", self.in_flight, self.replays));
                self.in_flight = 0;
                self.replays = 0;
            }
            if self.in_flight == 0 && self.replays == 0 && self.swallowed_keys.is_empty() {
                unsafe { remove_input_hooks(); }
            }
        } else if self.gaming_suspended {
            if unsafe { install_input_hooks() } {
                self.gaming_suspended = false;
                self.lose_track();
                unsafe { let _ = SetWindowTextW(self.status, &HSTRING::from(status_text(&self.dict))); }
            } else {
                unsafe { let _ = SetWindowTextW(self.status, w!("Gaming Safety: hooks could not be restored; restart Native Auto Correct.")); }
            }
        }
    }

    /// A key pressed while a correction is still arriving would land in the middle
    /// of it, so hold it back and queue it again behind the correction.
    fn defer(&mut self, k: &KBDLLHOOKSTRUCT) -> Option<Vec<INPUT>> {
        if self.since.elapsed() > Duration::from_millis(500) && (self.in_flight != 0 || self.replays != 0) {
            diagnostic(format!("watchdog_reset in_flight={} replays={}", self.in_flight, self.replays));
            (self.in_flight, self.replays) = (0, 0); // Windows dropped something
        }
        let replayed = k.dwExtraInfo == REPLAY || k.dwExtraInfo == REPLAY_PICK;
        if replayed {
            self.replays = self.replays.saturating_sub(1);
            // A queued key is already being replayed after the replacement. Never
            // enqueue it a second time: doing so can create duplicate characters.
            return None;
        }
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        if is_modifier(vk) || (self.in_flight == 0 && self.replays == 0) {
            return None;
        }
        self.replays += 1;
        let held_mods = held();
        let modifier_ok = (0..3).all(|m| held_mods[m] == (m == self.modifier));
        let emoji_modifier_ok = (0..3).all(|m| held_mods[m] == (m == self.emoji_modifier));
        let accept_modifier_ok = (0..3).all(|m| held_mods[m] == (m == self.accept_modifier));
        // The browsing and acceptance bindings share a modifier family: either
        // configured suggestion modifier may accompany either suggestion key.
        let suggestion_modifier_ok = modifier_ok || accept_modifier_ok;
        let is_pick = (self.browsing_enabled && ((vk.0 == self.accept_accept_key && suggestion_modifier_ok)
            || (self.suggestion_keys.contains(&vk.0) && modifier_ok)))
            || (vk.0 == self.emoji_accept_key && emoji_modifier_ok);
        if is_pick {
            // Preserve the virtual key: replaying its Unicode character would type
            // the shortcut into the word instead of selecting the next suggestion.
            let flags = if k.flags.contains(LLKHF_EXTENDED) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            return Some(vec![
                input(vk, k.scanCode as u16, flags, REPLAY_PICK),
                input(vk, k.scanCode as u16, flags | KEYEVENTF_KEYUP, REPLAY_PICK),
            ]);
        }
        let down = |v: VIRTUAL_KEY| unsafe { GetAsyncKeyState(v.0 as i32) } < 0;
        // keep the character as typed, even if Shift is released before it is replayed
        let typed = if down(VK_CONTROL) != down(VK_MENU) { None } else { translate(k) };
        let (vk, scan, flags) = match typed {
            Some(c) => (VIRTUAL_KEY(0), c as u16, KEYEVENTF_UNICODE),
            None if k.flags.contains(LLKHF_EXTENDED) => (vk, k.scanCode as u16, KEYEVENTF_EXTENDEDKEY),
            None => (vk, k.scanCode as u16, KEYBD_EVENT_FLAGS(0)),
        };
        Some(vec![input(vk, scan, flags, REPLAY), input(vk, scan, flags | KEYEVENTF_KEYUP, REPLAY)])
    }

    /// Returns what to type, and whether to swallow the key.
    fn key(&mut self, k: &KBDLLHOOKSTRUCT) -> (Action, bool) {
        const PASS: (Action, bool) = (Action::Pass, false);
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        let replay_pick = k.dwExtraInfo == REPLAY_PICK;
        if let Some(index) = self.suggestion_capturing.filter(|_| !is_modifier(vk)) {
            if unsafe { GetForegroundWindow() } == self.window {
                self.capture_suggestion(index, vk);
                return (Action::Pass, true);
            }
            self.suggestion_capturing = None;
            self.apply();
        }
        if self.accept_capturing && !is_modifier(vk) {
            if unsafe { GetForegroundWindow() } == self.window {
                self.capture_accept(vk);
                return (Action::Pass, true);
            }
            self.accept_capturing = false;
            self.apply();
        }
        if self.emoji_capturing && !is_modifier(vk) {
            if unsafe { GetForegroundWindow() } == self.window {
                self.capture_emoji(vk);
                return (Action::Pass, true);
            }
            self.emoji_capturing = false;
            self.apply();
        }
        if self.gaming_suspended || !self.checks[0]
            || is_modifier(vk)
        {
            return PASS;
        }
        self.check_foreground();
        if self.excluded_now {
            return PASS;
        }
        if focus::is_password() {
            self.engine.reset();
            self.hide_popup();
            // Tab or Enter leaves the password box
            if vk == VK_TAB || vk == VK_RETURN {
                focus::invalidate();
            }
            return PASS;
        }
        // Avoid touching games, video players, terminals and other surfaces unless
        // Windows positively identifies the focused control as editable text.
        if !focus::is_editable() {
            self.engine.reset();
            self.hide_popup();
            return PASS;
        }
        let ready = focus::safe_anchor().is_some();
        self.engine.suppress_autocorrect = focus::is_address_bar();
        let down = |v: VIRTUAL_KEY| unsafe { GetAsyncKeyState(v.0 as i32) } < 0;
        let (ctrl, alt) = (down(VK_CONTROL), down(VK_MENU));
        // the user's shortcut for picking a suggestion
        let pressed = held();
        let modifier_ok = (0..3).all(|m| pressed[m] == (m == self.modifier));
        let emoji_modifier_ok = (0..3).all(|m| pressed[m] == (m == self.emoji_modifier));
        let accept_modifier_ok = (0..3).all(|m| pressed[m] == (m == self.accept_modifier));
        // Treat the two suggestion modifiers as interchangeable. This permits,
        // for example, Shift+Enter when Shift is the browsing modifier and
        // acceptance is configured with no modifier (or a different one).
        let suggestion_modifier_ok = modifier_ok || accept_modifier_ok;
        if self.browsing_enabled && vk.0 == self.accept_accept_key && (suggestion_modifier_ok || replay_pick) {
            if let Some(i) = self.highlighted {
                if let Some(action) = self.choose(i) {
                    self.release = true;
                    return (action, true);
                }
            }
        }
        if vk.0 == self.emoji_accept_key && (emoji_modifier_ok || replay_pick) {
            if let Some(i) = self.suggestions.iter().position(|s| !s.chars().any(char::is_alphabetic)) {
                if let Some(action) = self.choose(i) {
                    self.release = true;
                    return (action, true);
                }
            }
        }
        let wanted = self.browsing_enabled.then(|| self.suggestion_keys.iter().position(|key| *key == vk.0)).flatten();
        if let Some(n) = wanted.filter(|_| modifier_ok || replay_pick) {
            if let Some(a) = self.choose(n) {
                self.release = true;
                return (a, true);
            }
        }
        // Whatever was suggested belongs to the text as it was before this key.
        self.suggestions.clear();
        self.highlighted = None;
        if down(VK_LWIN) || down(VK_RWIN) || (ctrl != alt) {
            self.lose_track(); // shortcuts move or edit text
            return PASS;
        }
        self.engine.hold = !ready;
        if let Some(context) = focus::context() {
            self.engine.context(context);
        }
        let action = match vk {
            VK_BACK => self.engine.on_backspace(),
            VK_RETURN => {
                let a = self.engine.on_enter(&self.dict, down(VK_SHIFT));
                self.hide_popup();
                focus::invalidate(); // sending may move focus
                a
            }
            VK_ESCAPE => {
                self.hide_popup();
                return PASS;
            }
            _ => match translate(k) {
                Some(c) => self.engine.on_char(c, &self.dict),
                None => {
                    self.lose_track(); // arrows, Tab, Delete, dead keys, ...
                    return PASS;
                }
            },
        };
        unsafe {
            let _ = PostMessageW(self.window, WM_REFRESH, WPARAM(0), LPARAM(0));
        }
        let rejected = self.engine.take_rejected_feedback();
        let accepted = self.engine.take_accepted_feedback();
        let corrected_word = self.engine.take_correction_feedback();
        if let Some((original, replacement)) = rejected {
            self.profile.record_rejection(&original, &replacement);
            if self.checks[7] { let _ = self.profile.add_word(&original); }
            self.dict = load_dictionary();
        } else if matches!(action, Action::Replace { .. }) {
            self.profile.record_correction(accepted);
        }
        if let Some(word) = corrected_word { self.profile.record_word_correction(&word); }
        let swallow = action != Action::Pass;
        (action, swallow)
    }

    fn refresh_popup(&mut self) {
        // A delayed refresh can arrive just after the user cycles the highlight.
        // Keep that explicit selection when the underlying suggestion list has
        // not changed; otherwise Space could fall through to normal auto-correction.
        let previous_suggestions = self.suggestions.clone();
        let previous_highlighted = self.highlighted;
        let mut list = if self.checks[0] && self.checks[2] { self.engine.suggestions(&self.dict) } else { Vec::new() };
        if self.checks[0] && self.checks[2] {
            for value in emoji::suggestions(self.engine.current_word()) {
                if !list.contains(&value) { list.push(value); }
            }
            list.truncate(5);
        }
        let (Some(anchor), false) = (focus::safe_anchor(), list.is_empty()) else {
            self.hide_popup();
            return;
        };
        // Suggestions are intentionally unselected when they first appear.
        // Only an explicit browsing shortcut (or a preserved selection while
        // the same list refreshes) may highlight one.
        let chosen = if previous_suggestions == list {
            previous_highlighted.filter(|&i| i < list.len())
        } else {
            None
        };
        self.suggestions = list;
        self.highlighted = chosen;
        self.style_popup();
        unsafe { show_bar(self.popup, &self.suggestions, chosen, anchor) };
    }

    /// Applies the two sliders to the box.
    fn style_popup(&self) {
        BAR_SIZE.store(self.sliders[0], Ordering::Relaxed);
        POPUP_POSITION.store(self.popup_position as i32, Ordering::Relaxed);
        let has_emoji = self.suggestions.iter().any(|s| !s.chars().any(char::is_alphabetic));
        let opacity = if has_emoji { self.sliders[2] } else { self.sliders[1] };
        unsafe {
            let mut style = GetWindowLongPtrW(self.popup, GWL_EXSTYLE) as u32;
            let solid = opacity >= 100;
            style = if solid { style & !WS_EX_LAYERED.0 } else { style | WS_EX_LAYERED.0 };
            SetWindowLongPtrW(self.popup, GWL_EXSTYLE, style as isize);
            if !solid {
                let alpha = (opacity * 255 / 100) as u8;
                let _ = SetLayeredWindowAttributes(self.popup, COLORREF(0), alpha, LWA_ALPHA);
            }
        }
    }
}

/// Sizes the box to its words and puts it above `r`, or below if there is no room.
unsafe fn show_bar(popup: HWND, words: &[String], chosen: Option<usize>, r: RECT) {
    let s = bar;
    let dc = GetDC(popup);
    let font = ui_font(15);
    let old = SelectObject(dc, font);
    let mut edges = Vec::new();
    let mut width = s(4);
    for word in words {
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &word.encode_utf16().collect::<Vec<_>>(), &mut size);
        let cell = (size.cx + s(36)).max(s(72));
        edges.push((width, width + cell));
        width += cell + s(4);
    }
    SelectObject(dc, old);
    let _ = DeleteObject(font);
    ReleaseDC(popup, dc);
    SHOWN.with(|shown| *shown.borrow_mut() = Shown { words: words.to_vec(), edges, chosen });
    let height = s(HEIGHT);
    let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(mon, &mut mi);
    let (x, y, width, height) = layout::place_popup_at(
        (r.left, r.top, r.right, r.bottom),
        (mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom),
        width, height, scale(4), POPUP_POSITION.load(Ordering::Relaxed) as u8,
    );
    let _ = SetWindowPos(popup, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let _ = InvalidateRect(popup, None, true);
}

fn is_modifier(vk: VIRTUAL_KEY) -> bool {
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_CAPITAL].contains(&vk)
}

fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark } },
    }
}

/// Shift, Ctrl, Alt.
fn held() -> [bool; 3] {
    [VK_SHIFT, VK_CONTROL, VK_MENU].map(|v| unsafe { GetAsyncKeyState(v.0 as i32) } < 0)
}

fn is_number(key: u16) -> bool {
    ('1' as u16..='3' as u16).contains(&key)
}

fn key_name(key: u16) -> String {
    if key == TAP {
        return "tap it alone".into();
    }
    if is_number(key) {
        return "+ 1, 2 or 3".into();
    }
    unsafe {
        let mut scan = MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC) << 16;
        // arrows, Insert, Home and friends are "extended" keys
        if (0x21..=0x2E).contains(&key) {
            scan |= 1 << 24;
        }
        let mut name = [0u16; 32];
        let n = GetKeyNameTextW(scan as i32, &mut name);
        format!("+ {}", String::from_utf16_lossy(&name[..n.max(0) as usize]))
    }
}

/// Lets go of any held modifier, so it cannot turn our Backspace into Ctrl+Backspace.
fn releases() -> Vec<INPUT> {
    let keys = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU];
    let down: Vec<_> = keys.into_iter().filter(|v| unsafe { GetAsyncKeyState(v.0 as i32) } < 0).collect();
    let mut out = Vec::new();
    if down.iter().any(|v| [VK_LMENU, VK_RMENU].contains(v)) {
        // an unused key in between stops Windows opening the menu bar
        out.push(input(VIRTUAL_KEY(0xE8), 0, KEYBD_EVENT_FLAGS(0), OURS));
        out.push(input(VIRTUAL_KEY(0xE8), 0, KEYEVENTF_KEYUP, OURS));
    }
    for v in down {
        let extended = if [VK_RCONTROL, VK_RMENU].contains(&v) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        out.push(input(v, 0, extended | KEYEVENTF_KEYUP, OURS));
    }
    out
}

/// The character a key press will produce in the focused app's keyboard layout.
fn translate(k: &KBDLLHOOKSTRUCT) -> Option<char> {
    if k.vkCode == VK_PACKET.0 as u32 {
        return char::from_u32(k.scanCode).filter(|c| !c.is_control());
    }
    unsafe {
        let mut state = [0u8; 256];
        for v in [VK_SHIFT, VK_CONTROL, VK_MENU, VK_RMENU] {
            if GetAsyncKeyState(v.0 as i32) < 0 {
                state[v.0 as usize] = 0x80;
            }
        }
        state[VK_CAPITAL.0 as usize] = (GetKeyState(VK_CAPITAL.0 as i32) & 1) as u8;
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        let mut buf = [0u16; 4];
        // flag 4: do not disturb the system's dead-key state
        let n = ToUnicodeEx(k.vkCode, k.scanCode, &state, &mut buf, 4, layout);
        if n != 1 {
            return None;
        }
        char::from_u32(buf[0] as u32).filter(|c| !c.is_control())
    }
}

fn process_name(window: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if ok.is_err() {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or("").to_lowercase()
    }
}

/// `release` is for picks made with a modifier still down.
fn send(action: Action, release: bool) {
    let Action::Replace { back, text, enter } = action else { return };
    // Releasing a modifier synthetically must also consume its eventual physical
    // keyup. Otherwise the target receives an unmatched release after the replacement.
    if release {
        let modifiers = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU];
        let held_physical = modifiers.into_iter()
            .filter(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
            .map(|vk| vk.0)
            .collect::<Vec<_>>();
        with(|a| a.swallowed_keys.extend(held_physical));
    }
    let mut inputs = if release { releases() } else { Vec::new() };
    let mut tap = |vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS| {
        inputs.push(input(vk, scan, flags, OURS));
        inputs.push(input(vk, scan, flags | KEYEVENTF_KEYUP, OURS));
    };
    for _ in 0..back {
        tap(VK_BACK, 0, KEYBD_EVENT_FLAGS(0));
    }
    for unit in text.encode_utf16() {
        tap(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
    }
    if enter {
        tap(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0));
    }
    with(|a| {
        a.in_flight += 1;
        a.since = Instant::now();
    });
    let result = inject(&inputs);
    diagnostic(format!("replacement back={back} utf16_units={} events_sent={}/{}", text.encode_utf16().count(), result.0, result.1));

    // Keep completion separate from the replacement batch. If SendInput rejects
    // the tail of a batch, the completion marker still gets its own attempt so
    // queued physical input is not held until the 500 ms watchdog expires.
    let completion = [input(VIRTUAL_KEY(0xE8), 0, KEYEVENTF_KEYUP, DONE)];
    if inject(&completion).0 == 0 {
        with(|a| a.in_flight = a.in_flight.saturating_sub(1));
        diagnostic("completion_marker_failed; in_flight_recovered_locally".to_string());
    }
}

/// Returns (events accepted, total events). Retries only the unsent tail.
fn inject(inputs: &[INPUT]) -> (usize, usize) {
    let mut offset = 0;
    while offset < inputs.len() {
        let sent = unsafe {
            SendInput(&inputs[offset..], std::mem::size_of::<INPUT>() as i32)
        } as usize;
        if sent == 0 {
            break;
        }
        offset += sent;
    }
    (offset, inputs.len())
}

unsafe extern "system" fn keyboard_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
        if k.dwExtraInfo != OURS && k.dwExtraInfo != REPLAY && k.dwExtraInfo != REPLAY_PICK && k.dwExtraInfo != DONE {
            diagnostic(format!("physical_{} vk={} scan={} flags={}", if down { "down" } else { "up" }, k.vkCode, k.scanCode, k.flags.0));
        }
        if k.dwExtraInfo == DONE {
            with(|a| a.in_flight = a.in_flight.saturating_sub(1));
            return LRESULT(1);
        }
        // REPLAY_PICK is an internal shortcut event. Its keydown is inspected below
        // to choose the suggestion, but neither half may reach the focused control.
        if !down && k.dwExtraInfo == REPLAY_PICK {
            return LRESULT(1);
        }
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        // Once a physical keydown is consumed, swallow auto-repeat keydowns too.
        // Otherwise a held/repeating Backspace can undo the correction, then send
        // subsequent Backspaces to the target and erase the restored word.
        if down && k.dwExtraInfo != OURS && k.dwExtraInfo != REPLAY && k.dwExtraInfo != REPLAY_PICK
            && with(|a| a.swallowed_keys.contains(&vk.0)).unwrap_or(false)
        {
            return LRESULT(1);
        }
        // A consumed keydown must have its matching keyup consumed as well. Passing
        // an orphan keyup through can leave native controls in inconsistent states.
        if !down && k.dwExtraInfo != OURS && k.dwExtraInfo != REPLAY && k.dwExtraInfo != REPLAY_PICK
            && with(|a| a.swallowed_keys.remove(&vk.0)).unwrap_or(false)
        {
            return LRESULT(1);
        }
        // Pass physical input through while outstanding key pairs drain; the
        // foreground timer then removes the hooks completely.
        if with(|a| a.gaming_suspended).unwrap_or(false) {
            if down && (k.dwExtraInfo == REPLAY || k.dwExtraInfo == REPLAY_PICK) {
                with(|a| a.replays = a.replays.saturating_sub(1));
            }
            return CallNextHookEx(None, code, wp, lp);
        }
        if k.dwExtraInfo != OURS && k.dwExtraInfo != REPLAY {
            if is_modifier(vk) {
                if let Some((action, swallow)) = with(|a| a.modifier_event(vk, down)) {
                    if let Some(action) = action {
                        send(action, true);
                    }
                    if swallow {
                        return LRESULT(1);
                    }
                }
            } else if down {
                with(|a| a.tap = None);
            }
        }
        if down && k.dwExtraInfo != OURS {
            // injections happen outside the borrow
            if let Some(Some(again)) = with(|a| a.defer(k)) {
                diagnostic(format!("deferred_key vk={} replay_events={}", vk.0, again.len()));
                // The physical keydown was consumed while it was queued. Consume
                // its matching keyup too; otherwise the target sees an orphan release.
                with(|a| { a.swallowed_keys.insert(vk.0); });
                inject(&again);
                return LRESULT(1);
            }
            if let Some((action, swallow)) = with(|a| a.key(k)) {
                let release = with(|a| std::mem::take(&mut a.release)) == Some(true);
                if swallow && k.dwExtraInfo != REPLAY_PICK {
                    with(|a| { a.swallowed_keys.insert(vk.0); });
                }
                send(action, release);
                if swallow || k.dwExtraInfo == REPLAY_PICK {
                    return LRESULT(1);
                }
            } else if k.dwExtraInfo == REPLAY_PICK {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let msg = wp.0 as u32;
    if code >= 0 && (msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN || msg == WM_MOUSEWHEEL) {
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        with(|a| {
            a.tap = None;
            if msg != WM_MOUSEWHEEL && WindowFromPoint(m.pt) != a.popup {
                a.lose_track(); // the cursor probably moved
            }
        });
    }
    CallNextHookEx(None, code, wp, lp)
}

fn scale(v: i32) -> i32 {
    // Use the foreground monitor's DPI rather than the primary monitor's DPI.
    // This keeps the popup proportional when the user moves between displays.
    let dpi = unsafe {
        let hwnd = GetForegroundWindow();
        let d = GetDpiForWindow(hwnd);
        if d == 0 { GetDpiForSystem() } else { d }
    };
    v * dpi as i32 / 96
}

/// Box measurements: screen scaling, then the user's size slider.
fn bar(v: i32) -> i32 {
    scale(v) * BAR_SIZE.load(Ordering::Relaxed) / 100
}

unsafe fn ui_font(size: i32) -> HFONT {
    // Windows 11's font; Windows substitutes Segoe UI elsewhere
    CreateFontW(-bar(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI Variable Text"))
}

fn dark_mode() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light as *mut u32).cast()),
            Some(&mut size),
        )
    };
    light == 0
}

/// Sets the per-user Windows touch-keyboard autocorrection preference.
/// Open native text apps may need restarting before they pick up the change.
fn set_native_autocorrect(disabled: bool) -> bool {
    let value: u32 = if disabled { 0 } else { 1 };
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Input\\Settings"),
            w!("EnableAutocorrection"),
            REG_DWORD.0,
            Some((&value as *const u32).cast()),
            std::mem::size_of::<u32>() as u32,
        ).0 == 0
    }
}

/// Adds or removes the per-user Windows sign-in startup entry.
/// Keep the executable path as UTF-16 so non-ASCII usernames work correctly.
fn set_run_at_startup(enabled: bool) -> bool {
    unsafe {
        if enabled {
            let Ok(executable) = std::env::current_exe() else { return false; };
            let mut command = vec![34u16];
            command.extend(executable.as_os_str().encode_wide());
            command.extend([34u16, 0]);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                w!("Native Auto Correct"),
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * std::mem::size_of::<u16>()) as u32,
            ).0 == 0
        } else {
            let result = RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                w!("Native Auto Correct"),
            );
            result.0 == 0 || result.0 == 2 || result.0 == 3
        }
    }
}

/// Windows colours are written blue-green-red.
const fn rgb(v: u32) -> COLORREF {
    COLORREF(((v & 0xFF) << 16) | (v & 0xFF00) | (v >> 16))
}

unsafe fn fill(dc: HDC, area: RECT, color: COLORREF, radius: i32) {
    let brush = CreateSolidBrush(color);
    let old_brush = SelectObject(dc, brush);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let _ = RoundRect(dc, area.left, area.top, area.right + 1, area.bottom + 1, radius, radius);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(brush);
}

unsafe fn paint_popup(hwnd: HWND, dc: HDC) {
    let s = bar;
    let dark = dark_mode();
    let (back, chip, text, faint, accent) = if dark {
        (rgb(0x2C2C2C), rgb(0x24495E), rgb(0xFFFFFF), rgb(0x9E9E9E), rgb(0x60CDFF))
    } else {
        (rgb(0xF9F9F9), rgb(0xDCEEFF), rgb(0x1A1A1A), rgb(0x8A8A8A), rgb(0x005FB8))
    };
    let mut area = RECT::default();
    let _ = GetClientRect(hwnd, &mut area);
    let brush = CreateSolidBrush(back);
    FillRect(dc, &area, brush);
    let _ = DeleteObject(brush);
    let (font, small) = (ui_font(15), ui_font(10));
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    SHOWN.with(|shown| {
        let shown = shown.borrow();
        for (i, (word, &(left, right))) in shown.words.iter().zip(&shown.edges).enumerate() {
            let mut cell = RECT { left, top: s(4), right, bottom: area.bottom - s(4) };
            if shown.chosen == Some(i) {
                fill(dc, cell, chip, s(8));
                let mid = (left + right) / 2;
                fill(dc, RECT { left: mid - s(8), top: cell.bottom - s(3), right: mid + s(8), bottom: cell.bottom }, accent, s(3));
            }
            // small number: the Ctrl shortcut
            SelectObject(dc, small);
            SetTextColor(dc, faint);
            if NUMBERED.load(Ordering::Relaxed) {
                let number: Vec<u16> = (i + 1).to_string().encode_utf16().collect();
                let _ = TextOutW(dc, left + s(7), cell.top + s(4), &number);
            }
            SelectObject(dc, font);
            SetTextColor(dc, text);
            let mut label: Vec<u16> = word.encode_utf16().collect();
            cell.left += s(8);
            DrawTextW(dc, &mut label, &mut cell, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
    });
    SelectObject(dc, old);
    let _ = DeleteObject(font);
    let _ = DeleteObject(small);
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            let x = (lp.0 & 0xFFFF) as i32;
            let Some(row) = SHOWN.with(|s| s.borrow().edges.iter().position(|e| x >= e.0 && x < e.1)) else {
                return LRESULT(0);
            };
            if let Some(Some(action)) = with(|a| a.choose(row)) {
                send(action, true);
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1), // WM_PAINT draws everything
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_popup(hwnd, dc);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}



fn stats_text(tab: usize) -> String {
    with(|a| match tab {
        0 => {
            let mut words = a.profile.corrected_words.iter().collect::<Vec<_>>();
            words.sort_by(|(word_a, count_a), (word_b, count_b)| {
                count_b.cmp(count_a).then_with(|| word_a.cmp(word_b))
            });
            if words.is_empty() { "No corrected words recorded yet.".to_string() }
            else { words.into_iter().map(|(word, count)| format!("{word}    {count}")).collect::<Vec<_>>().join("\r\n") }
        }
        1 => {
            if a.profile.rejected_pairs.is_empty() { "No rejected corrections recorded yet.".to_string() }
            else { a.profile.rejected_pairs.iter().map(|(original, replacement)| format!("{original}  →  {replacement}")).collect::<Vec<_>>().join("\r\n") }
        }
        _ => {
            if a.profile.personal_words.is_empty() { "Your personal dictionary is empty.".to_string() }
            else { a.profile.personal_words.iter().cloned().collect::<Vec<_>>().join("\r\n") }
        }
    }).unwrap_or_default()
}

fn refresh_stats() {
    let (tab, content) = STATS_UI.with(|s| s.borrow().as_ref().map(|ui| (ui.tab, ui.content))).unwrap_or((HWND::default(), HWND::default()));
    if tab.0.is_null() || content.0.is_null() { return; }
    let index = unsafe { SendMessageW(tab, TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0.max(0) as usize };
    unsafe {
        SendMessageW(content, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
        for line in stats_text(index).split("\r\n").filter(|line| !line.is_empty()) {
            let wide = HSTRING::from(line);
            SendMessageW(content, LB_ADDSTRING, WPARAM(0), LPARAM(wide.as_ptr() as isize));
        }
    }
}

fn open_stats(owner: HWND) {
    unsafe {
        if let Some(old) = STATS_UI.with(|s| s.borrow().as_ref().map(|ui| ui.window)) {
            let _ = DestroyWindow(old);
        }
        let instance: HINSTANCE = match GetModuleHandleW(None) { Ok(h) => h.into(), Err(_) => return };
        let window = match CreateWindowExW(
            WS_EX_DLGMODALFRAME, w!("Native Auto CorrectStats"), w!("You Suck at Typing"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT, CW_USEDEFAULT, 600, 430, owner, None, instance, None
        ) { Ok(h) => h, Err(_) => return };
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let tab = CreateWindowExW(
            Default::default(), w!("SysTabControl32"), w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0),
            12, 12, 560, 34, window, HMENU(301usize as *mut _), instance, None
        ).unwrap_or_default();
        let content = CreateWindowExW(
            WS_EX_CLIENTEDGE, w!("LISTBOX"), w!(""),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0001 | 0x0100 | 0x00200000),
            12, 54, 560, 320, window, HMENU(302usize as *mut _), instance, None
        ).unwrap_or_default();
        for (index, label) in ["Correction leaderboard", "Rejected corrections", "Personal dictionary"].iter().enumerate() {
            let mut text: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let mut item = NativeTabItem {
                mask: 1, state: 0, state_mask: 0, text: PWSTR(text.as_mut_ptr()),
                text_max: text.len() as i32, image: -1, param: LPARAM(0)
            };
            let _ = SendMessageW(tab, TCM_INSERTITEMW, WPARAM(index), LPARAM((&mut item as *mut NativeTabItem) as isize));
        }
        for h in [tab, content] {
            SendMessageW(h, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        }
        STATS_UI.with(|s| *s.borrow_mut() = Some(StatsUi { window, tab, content }));
        refresh_stats();
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(window);
    }
}

unsafe extern "system" fn stats_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NOTIFY => {
            let header = &*(lp.0 as *const NativeNotifyHeader);
            if header.code == TCN_SELCHANGE {
                refresh_stats();
                return LRESULT(0);
            }
        }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); return LRESULT(0); }
        WM_DESTROY => {
            STATS_UI.with(|s| {
                let matches = { s.borrow().as_ref().is_some_and(|ui| ui.window == hwnd) };
                if matches { *s.borrow_mut() = None; }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn manager_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 1024];
    let n = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize]).trim().to_string()
}

fn manager_values(kind: ManagerKind) -> Vec<String> {
    with(|a| match kind {
        ManagerKind::PersonalWords => a.profile.personal_words.iter().cloned().collect(),
        ManagerKind::ExcludedApps => a.exclude.clone(),
    }).unwrap_or_default()
}

fn refresh_manager() {
    let (kind, list) = MANAGER.with(|m| m.borrow().as_ref().map(|ui| (ui.kind, ui.list))).unwrap_or((ManagerKind::PersonalWords, HWND::default()));
    if list.0.is_null() { return; }
    unsafe { SendMessageW(list, LB_RESETCONTENT, WPARAM(0), LPARAM(0)); }
    for value in manager_values(kind) {
        let wide = HSTRING::from(value);
        unsafe { SendMessageW(list, LB_ADDSTRING, WPARAM(0), LPARAM(wide.as_ptr() as isize)); }
    }
}

fn open_manager(owner: HWND, kind: ManagerKind) {
    unsafe {
        if let Some(old) = MANAGER.with(|m| m.borrow().as_ref().map(|v| v.window)) {
            let _ = DestroyWindow(old);
        }
        let instance: HINSTANCE = match GetModuleHandleW(None) { Ok(h) => h.into(), Err(_) => return };
        let title = match kind {
            ManagerKind::PersonalWords => "Personal Dictionary",
            ManagerKind::ExcludedApps => "Excluded Applications",
        };
        let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let window = match CreateWindowExW(
            WS_EX_DLGMODALFRAME, w!("Native Auto CorrectManager"), &HSTRING::from(title),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT, CW_USEDEFAULT, scale(660), scale(540), owner, None, instance, None
        ) { Ok(h) => h, Err(_) => return };
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let control = |class: PCWSTR, text: &str, style: u32, x: i32, y: i32, width: i32, height: i32, id: usize| -> HWND {
            let h = CreateWindowExW(
                Default::default(), class, &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                scale(x), scale(y), scale(width), scale(height), window, HMENU(id as *mut _), instance, None
            ).unwrap_or_default();
            if !h.0.is_null() { SendMessageW(h, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1)); }
            h
        };
        control(w!("STATIC"), if kind == ManagerKind::PersonalWords { "Word to add" } else { "Executable name (example: game.exe)" }, 0, 16, 14, 420, 22, 0);
        let entry = control(w!("EDIT"), "", 0x00800000 | 0x00000080 | 0x00010000, 16, 42, 430, 28, ID_MANAGER_ENTRY);
        control(w!("BUTTON"), "Add", 0, 456, 42, 80, 28, ID_MANAGER_ADD);
        control(w!("BUTTON"), "Remove selected", 0, 544, 42, 100, 28, ID_MANAGER_REMOVE);
        let list = control(w!("LISTBOX"), "", 0x00000001 | 0x00000040 | 0x00200000 | 0x00800000, 16, 82, 628, 300, ID_MANAGER_LIST);
        control(w!("STATIC"), "Import / export file path", 0, 16, 394, 320, 22, 0);
        let default_path = match kind {
            ManagerKind::PersonalWords => data_dir().join("personal_words.txt"),
            ManagerKind::ExcludedApps => data_dir().join("excluded_apps.txt"),
        };
        let path_text = default_path.to_string_lossy().to_string();
        let path = control(w!("EDIT"), &path_text, 0x00800000 | 0x00000080 | 0x00010000, 16, 420, 628, 28, ID_MANAGER_PATH);
        control(w!("BUTTON"), "Import", 0, 16, 464, 100, 30, ID_MANAGER_IMPORT);
        control(w!("BUTTON"), "Export", 0, 128, 464, 100, 30, ID_MANAGER_EXPORT);
        control(w!("BUTTON"), "Done", 0, 544, 464, 100, 30, ID_MANAGER_CLOSE);
        MANAGER.with(|m| *m.borrow_mut() = Some(ManagerUi { kind, window, list, entry, path }));
        refresh_manager();
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(entry);
    }
}

unsafe extern "system" fn manager_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            let ui = MANAGER.with(|m| m.borrow().as_ref().filter(|u| u.window == hwnd).map(|u| (u.kind, u.list, u.entry, u.path)));
            let Some((kind, list, entry, path)) = ui else { return DefWindowProcW(hwnd, msg, wp, lp) };
            match id {
                ID_MANAGER_ADD => {
                    let value = manager_text(entry);
                    with(|a| match kind {
                        ManagerKind::PersonalWords => {
                            let _ = a.profile.add_word(&value);
                            a.dict = load_dictionary();
                        }
                        ManagerKind::ExcludedApps => {
                            let name = value.trim().to_lowercase();
                            if !name.is_empty() && name.ends_with(".exe") && !name.contains(['\\', '/', ':']) && !a.exclude.contains(&name) {
                                a.exclude.push(name);
                                a.exclude.sort();
                                a.save_settings();
                            }
                        }
                    });
                    let _ = SetWindowTextW(entry, w!(""));
                    refresh_manager();
                }
                ID_MANAGER_REMOVE => {
                    let index = SendMessageW(list, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
                    if index >= 0 {
                        let mut buffer = [0u16; 256];
                        let n = SendMessageW(list, LB_GETTEXT, WPARAM(index as usize), LPARAM(buffer.as_mut_ptr() as isize)).0;
                        let value = String::from_utf16_lossy(&buffer[..(n.max(0) as usize).min(buffer.len())]);
                        with(|a| match kind {
                            ManagerKind::PersonalWords => {
                                let _ = a.profile.remove_word(&value);
                                a.dict = load_dictionary();
                            }
                            ManagerKind::ExcludedApps => {
                                a.exclude.retain(|v| !v.eq_ignore_ascii_case(&value));
                                a.save_settings();
                            }
                        });
                        refresh_manager();
                    }
                }
                ID_MANAGER_IMPORT => {
                    let file = PathBuf::from(manager_text(path));
                    with(|a| match kind {
                        ManagerKind::PersonalWords => {
                            let _ = a.profile.import_words(&file);
                            a.dict = load_dictionary();
                        }
                        ManagerKind::ExcludedApps => {
                            if let Ok(body) = std::fs::read_to_string(&file) {
                                for line in body.lines() {
                                    let name = line.trim().to_lowercase();
                                    if name.ends_with(".exe") && !name.contains(['\\', '/', ':']) && !a.exclude.contains(&name) {
                                        a.exclude.push(name);
                                    }
                                }
                                a.exclude.sort();
                                a.save_settings();
                            }
                        }
                    });
                    refresh_manager();
                }
                ID_MANAGER_EXPORT => {
                    let file = PathBuf::from(manager_text(path));
                    with(|a| match kind {
                        ManagerKind::PersonalWords => { let _ = a.profile.export_words(&file); }
                        ManagerKind::ExcludedApps => {
                            let body = format!("{}\n", a.exclude.join("\n"));
                            let _ = std::fs::write(file, body);
                        }
                    });
                }
                ID_MANAGER_CLOSE => { let _ = DestroyWindow(hwnd); }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); return LRESULT(0); }
        WM_DESTROY => {
            MANAGER.with(|m| {
                if m.borrow().as_ref().is_some_and(|u| u.window == hwnd) { *m.borrow_mut() = None; }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn app_icon(size: u32) -> HICON {
    static ICONS: [AtomicIsize; 3] = [
        AtomicIsize::new(0),
        AtomicIsize::new(0),
        AtomicIsize::new(0),
    ];
    let (slot, target) = match size {
        0..=20 => (0, 16u32),
        21..=40 => (1, 32u32),
        _ => (2, 48u32),
    };
    let cached = ICONS[slot].load(Ordering::Relaxed);
    if cached != 0 {
        return HICON(cached as *mut _);
    }

    // Select the closest image from the multi-resolution ICO generated from the NAC thumbnail.
    let ico = include_bytes!("../../assets/NAC-icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut selected = None;
    let mut selected_delta = u32::MAX;
    for index in 0..count {
        let entry = 6 + index * 16;
        let width = if ico[entry] == 0 { 256 } else { ico[entry] as u32 };
        let height = if ico[entry + 1] == 0 { 256 } else { ico[entry + 1] as u32 };
        if width != height { continue; }
        let delta = width.abs_diff(target);
        if delta < selected_delta {
            let length = u32::from_le_bytes(ico[entry + 8..entry + 12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(ico[entry + 12..entry + 16].try_into().unwrap()) as usize;
            selected = Some(&ico[offset..offset + length]);
            selected_delta = delta;
        }
        if delta == 0 { break; }
    }
    let icon = selected
        .and_then(|image| CreateIconFromResourceEx(image, BOOL(1), 0x0003_0000, target as i32, target as i32, LR_DEFAULTCOLOR).ok())
        .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
    ICONS[slot].store(icon.0 as isize, Ordering::Relaxed);
    icon
}

fn tray(hwnd: HWND, add: bool) {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: app_icon(48),
            ..Default::default()
        };
        for (d, c) in data.szTip.iter_mut().zip("Native Auto Correct".encode_utf16()) {
            *d = c;
        }
        let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data);
    }
}

fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Fetches the Wikipedia list as plain wikitext.
fn download() -> Result<usize> {
    unsafe {
        let session = WinHttpOpen(w!("Native Auto Correct/0.1 (personal autocorrect)"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        let connect = WinHttpConnect(session, w!("en.wikipedia.org"), 443, 0);
        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            w!("/wiki/Wikipedia:Lists_of_common_misspellings/For_machines?action=raw"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let result = (|| -> Result<usize> {
            if request.is_null() {
                return Err(windows::core::Error::from_win32());
            }
            WinHttpSendRequest(request, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request, std::ptr::null_mut())?;
            let mut body = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let mut n = 0;
                WinHttpReadData(request, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut n)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n as usize]);
            }
            let text = String::from_utf8_lossy(&body);
            // An error page must not replace a good list.
            let count = Dictionary::new(&text, "").typo_count();
            if count < 1000 {
                return Err(windows::core::Error::from(E_FAIL));
            }
            std::fs::write(data_dir().join("typos.txt"), text.as_bytes()).map_err(|_| windows::core::Error::from(E_FAIL))?;
            Ok(count)
        })();
        for h in [request, connect, session] {
            if !h.is_null() {
                let _ = WinHttpCloseHandle(h);
            }
        }
        result
    }
}

fn status_text(dict: &Dictionary) -> String {
    let n = dict.typo_count();
    if n < 1000 {
        format!("{n} built-in fixes. Download the full list.")
    } else {
        format!("{n} fixes loaded.")
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            SETTINGS_UI.with(|state| {
                if let Some(ui) = state.borrow().as_ref() {
                    let mut client = RECT::default();
                    let _ = GetClientRect(hwnd, &mut client);
                    let width = (client.right - client.left).max(1);
                    let scale = width as f64 / ui.base_client_width.max(1) as f64;
                    for (child, base) in &ui.child_layout {
                        let x = (base.left as f64 * scale).round() as i32;
                        let child_width = ((base.right - base.left) as f64 * scale).round() as i32;
                        let _ = MoveWindow(*child, x, base.top, child_width.max(1), (base.bottom - base.top).max(1), true);
                    }
                }
            });
        }
        WM_MOVE => {
            // Keep the settings window inside the work area of whichever
            // monitor it was dragged onto. On narrow portrait displays, shrink
            // the client width and proportionally reflow every child control.
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if !monitor.0.is_null() {
                let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    let mut rect = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rect);
                    let work = info.rcWork;
                    let work_width = work.right - work.left;
                    let work_height = work.bottom - work.top;
                    let width = (rect.right - rect.left).min(work_width).max(1);
                    let height = (rect.bottom - rect.top).min(work_height).max(1);
                    let x = rect.left.clamp(work.left, (work.right - width).max(work.left));
                    let y = rect.top.clamp(work.top, (work.bottom - height).max(work.top));
                    if x != rect.left || y != rect.top || width != rect.right - rect.left || height != rect.bottom - rect.top {
                        let _ = SetWindowPos(hwnd, HWND::default(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
        }
        WM_NOTIFY => {
            let header = &*(lp.0 as *const NativeNotifyHeader);
            let tab = SETTINGS_UI.with(|state| state.borrow().as_ref().map(|ui| ui.tab));
            if tab == Some(header.hwnd_from) && header.code == TCN_SELCHANGE {
                let index = SendMessageW(header.hwnd_from, TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0.max(0) as usize;
                show_settings_page(index.min(4));
                return LRESULT(0);
            }
        }
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            match id {
                ID_STARTUP_ENABLED if lp.0 != 0 => {
                    let on = SendMessageW(HWND(lp.0 as *mut _), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                    with(|a| {
                        if set_run_at_startup(on) {
                            a.run_at_startup = on;
                            a.apply();
                            a.save_settings();
                            let message = if on { "Native Auto Correct will start when you sign in to Windows." } else { "Automatic startup has been disabled." };
                            let _ = SetWindowTextW(a.status, &HSTRING::from(message));
                        } else {
                            a.apply();
                            let _ = SetWindowTextW(a.status, w!("Could not update the Windows startup setting."));
                        }
                    });
                }
                ID_BROWSING_ENABLED if lp.0 != 0 => {
                    let on = SendMessageW(HWND(lp.0 as *mut _), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                    with(|a| { a.browsing_enabled = on; a.apply(); a.save_settings(); a.lose_track(); });
                }
                ID_MODIFIER if (wp.0 >> 16) == 1 => {
                    let choice = SendMessageW(HWND(lp.0 as *mut _), CB_GET, WPARAM(0), LPARAM(0)).0 as usize;
                    with(|a| {
                        a.load_settings();
                        a.modifier = choice.min(NO_MODIFIER);
                        a.apply();
                        a.save_settings();
                    });
                }
                ID_SUGGESTION_KEY_1 | ID_SUGGESTION_KEY_2 | ID_SUGGESTION_KEY_3 => {
                    let index = (id - ID_SUGGESTION_KEY_1) as usize;
                    with(|a| {
                        a.suggestion_capturing = Some(index);
                        a.apply();
                        let _ = SetFocus(a.window);
                    });
                }
                ID_ACCEPT_MODIFIER if (wp.0 >> 16) == 1 => {
                    let choice = SendMessageW(HWND(lp.0 as *mut _), CB_GET, WPARAM(0), LPARAM(0)).0 as usize;
                    with(|a| { a.load_settings(); a.accept_modifier = choice.min(NO_MODIFIER); a.apply(); a.save_settings(); });
                }
                ID_ACCEPT_KEY => {
                    with(|a| { a.accept_capturing = true; a.apply(); let _ = SetFocus(a.window); });
                }
                ID_EMOJI_MODIFIER if (wp.0 >> 16) == 1 => {
                    let choice = SendMessageW(HWND(lp.0 as *mut _), CB_GET, WPARAM(0), LPARAM(0)).0 as usize;
                    with(|a| { a.load_settings(); a.emoji_modifier = choice.min(NO_MODIFIER); a.apply(); a.save_settings(); });
                }
                ID_EMOJI_KEY => {
                    with(|a| {
                        a.emoji_capturing = true;
                        a.apply();
                        let _ = SetFocus(a.window);
                    });
                }
                ID_POSITION if (wp.0 >> 16) == 1 => {
                    let choice = SendMessageW(HWND(lp.0 as *mut _), CB_GET, WPARAM(0), LPARAM(0)).0 as usize;
                    with(|a| { a.load_settings(); a.popup_position = choice.min(2); a.apply(); a.save_settings(); });
                }
                1..=11 if lp.0 != 0 => {
                    let on = SendMessageW(HWND(lp.0 as *mut _), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                    with(|a| {
                        a.load_settings(); // keep hand edits to the file
                        a.checks[id - 1] = on;
                        if id == 10 {
                            let result = set_native_autocorrect(on);
                            let message = if result { if on { "Windows built-in autocorrect disabled. Restart open apps to apply." } else { "Windows built-in autocorrect enabled. Restart open apps to apply." } } else { "Could not change the Windows autocorrect setting." };
                            let _ = SetWindowTextW(a.status, &HSTRING::from(message));
                        }
                        a.apply();
                        a.save_settings();
                        a.lose_track();
                    });
                }
                ID_DOWNLOAD => {
                    with(|a| SetWindowTextW(a.status, w!("Downloading...")));
                    let target = hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let ok = download().is_ok();
                        let _ = PostMessageW(HWND(target as *mut _), WM_DOWNLOADED, WPARAM(usize::from(ok)), LPARAM(0));
                    });
                }
                ID_DIAGNOSTICS => {
                    start_diagnostics();
                    with(|a| { a.diagnostics = true; a.save_settings(); let _ = SetWindowTextW(a.status, w!("Input and performance logging started in separate files.")); });
                }
                ID_STOP_DIAGNOSTICS => {
                    stop_diagnostics();
                    with(|a| { a.diagnostics = false; a.save_settings(); let _ = SetWindowTextW(a.status, w!("Input and performance logs saved for this session.")); });
                }
                ID_LOG_FILE => {
                    ShellExecuteW(hwnd, w!("open"), &HSTRING::from(data_dir().as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
                ID_FILE => {
                    with(|a| a.save_settings());
                    ShellExecuteW(hwnd, w!("open"), &HSTRING::from(data_dir().as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
                ID_PERSONAL => open_manager(hwnd, ManagerKind::PersonalWords),
                ID_EXCLUSIONS => {
                    with(|a| a.save_settings());
                    open_manager(hwnd, ManagerKind::ExcludedApps);
                }
                ID_STATS => open_stats(hwnd),
                ID_BACKUP_CREATE | ID_BACKUP_RESTORE => {
                    let restore = id == ID_BACKUP_RESTORE;
                    let backup = data_dir().join("Backup");
                    let prompt = if restore { "Restore the saved backup? Current settings and personal data will be replaced." } else { "Create or update a backup of your current settings and personal data?" };
                    if MessageBoxW(hwnd, &HSTRING::from(prompt), w!("Native Auto Correct backup"), MB_YESNO | MB_ICONQUESTION) != IDYES { return LRESULT(0); }
                    with(|a| {
                        if !restore { a.save_settings(); }
                        let result = if restore { a.profile.restore_from(&backup) } else { a.profile.backup_to(&backup) };
                        let message = if result.is_ok() { if restore { "Backup restored." } else { "Backup created." } } else { "Backup operation failed. Check the Native Auto Correct data folder." };
                        let _ = MessageBoxW(hwnd, &HSTRING::from(message), w!("Native Auto Correct"), MB_OK | if result.is_ok() { MB_ICONINFORMATION } else { MB_ICONERROR });
                        if result.is_ok() && restore { a.dict = load_dictionary(); a.load_settings(); }
                    });
                }
                ID_SHOW => show(hwnd),
                ID_QUIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
        }
        WM_HSCROLL => {
            let track = HWND(lp.0 as *mut _);
            let value = SendMessageW(track, TB_GETPOS, WPARAM(0), LPARAM(0)).0 as i32;
            with(|a| {
                let Some(i) = a.tracks.iter().position(|t| *t == track) else { return };
                a.load_settings();
                a.sliders[i] = value;
                a.apply();
                a.save_settings();
                // show a sample next to the settings window
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let sample = ["sample", "preview", "words"].map(String::from);
                show_bar(a.popup, &sample, Some(0), r);
            });
            SetTimer(hwnd, 3, 1500, None);
            return LRESULT(0);
        }
        WM_DOWNLOADED => {
            with(|a| {
                a.dict = load_dictionary();
                let text = if wp.0 == 1 { status_text(&a.dict) } else { "Download failed. See README.".into() };
                let _ = SetWindowTextW(a.status, &HSTRING::from(text));
            });
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) != 0 {
                with(|a| {
                    a.load_settings();
                    a.profile = Profile::open(profile::data_dir());
                    a.dict = load_dictionary();
                    let _ = SetWindowTextW(a.status, &HSTRING::from(status_text(&a.dict)));
                });
            }
        }
        WM_REFRESH => {
            // give the focus thread time to see the new caret position
            SetTimer(hwnd, 1, 90, None);
        }
        WM_TIMER if wp.0 == 2 => {
            // notice window switches before the first key is pressed
            with(|a| a.check_foreground());
        }
        WM_TIMER if wp.0 == 4 => {
            // Shell surfaces such as Windows Search can raise their own
            // topmost windows after this popup is shown. Reassert only the
            // popup's Z-order while visible; never activate it or steal focus.
            with(|a| {
                if IsWindowVisible(a.popup).as_bool() {
                    let _ = SetWindowPos(
                        a.popup,
                        HWND_TOPMOST,
                        0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                }
            });
        }
        WM_TIMER if wp.0 == 3 => {
            let _ = KillTimer(hwnd, 3);
            with(|a| a.hide_popup());
        }
        WM_TIMER => {
            let _ = KillTimer(hwnd, 1);
            // paint at once, after the borrow has ended
            if let Some(popup) = with(|a| {
                a.refresh_popup();
                a.popup
            }) {
                let _ = UpdateWindow(popup);
            }
        }
        WM_TRAY => match lp.0 as u32 {
            WM_LBUTTONUP => show(hwnd),
            WM_RBUTTONUP => {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, ID_SHOW, w!("Settings"));
                    let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit"));
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, None);
                    let _ = DestroyMenu(menu);
                }
            }
            _ => {}
        },
        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return LRESULT(0);
        }
        WM_DESTROY => {
            tray(hwnd, false);
            PostQuitMessage(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn fatal(message: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Native Auto Correct"), MB_ICONERROR);
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // A second copy would correct everything twice.
        let _mutex = CreateMutexW(None, true, w!("Native Auto CorrectSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        HOOK_INSTANCE.store(instance.0 as isize, Ordering::Relaxed);
        for (class, proc_, brush) in [
            (w!("Native Auto CorrectMain"), main_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT, COLOR_BTNFACE),
            (w!("Native Auto CorrectPopup"), popup_proc, COLOR_WINDOW),
            (w!("Native Auto CorrectManager"), manager_proc, COLOR_BTNFACE),
            (w!("Native Auto CorrectStats"), stats_proc, COLOR_BTNFACE),
        ] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc_),
                hInstance: instance,
                hIcon: app_icon(32),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: HBRUSH((brush.0 + 1) as isize as *mut _),
                ..Default::default()
            });
        }
        let s = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let window = CreateWindowExW(Default::default(), w!("Native Auto CorrectMain"), w!("Native Auto Correct"), style, CW_USEDEFAULT, CW_USEDEFAULT, s(540), s(610), None, None, instance, None)?;
        let _ = SendMessageW(window, WM_SETICON, WPARAM(0), LPARAM(app_icon(48).0 as isize));
        let _ = SendMessageW(window, WM_SETICON, WPARAM(1), LPARAM(app_icon(16).0 as isize));
        let popup = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Native Auto CorrectPopup"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, instance, None)?;

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(popup, DWMWA_WINDOW_CORNER_PREFERENCE, (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(), 4);
        let border = if dark_mode() { rgb(0x454545) } else { rgb(0xDADADA) };
        let _ = DwmSetWindowAttribute(popup, DWMWA_BORDER_COLOR, (&border as *const COLORREF).cast(), 4);

        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: 8, dwICC: ICC_BAR_CLASSES | ICC_TAB_CLASSES | ICC_WIN95_CLASSES });
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let control = |class: PCWSTR, text: &str, style: i32, y: i32, width: i32, x: i32, id: usize| -> Result<HWND> {
            let h = CreateWindowExW(Default::default(), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32), s(x), s(y), s(width), s(26), window, HMENU(id as *mut _), instance, None)?;
            SendMessageW(h, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            Ok(h)
        };
        let mut pages: [Vec<HWND>; 5] = std::array::from_fn(|_| Vec::new());
        let tab = CreateWindowExW(Default::default(), w!("SysTabControl32"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0),
            s(12), s(12), s(500), s(36), window, HMENU(300usize as *mut _), instance, None)?;
        SendMessageW(tab, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        for (index, label) in ["Typing", "Suggestions", "Shortcuts", "Safety", "Tools"].iter().enumerate() {
            let mut label: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let mut item = NativeTabItem { mask: 1, state: 0, state_mask: 0, text: PWSTR(label.as_mut_ptr()),
                text_max: label.len() as i32, image: -1, param: LPARAM(0) };
            let _ = SendMessageW(tab, TCM_INSERTITEMW, WPARAM(index), LPARAM((&mut item as *mut NativeTabItem) as isize));
        }

        // Typing: core correction and learning preferences.
        let mut boxes = [HWND::default(); 11];
        for i in 0..9 {
            boxes[i] = control(w!("BUTTON"), CHECKS[i].1, BS_AUTOCHECKBOX, 66 + i as i32 * 42, 470, 24, i + 1)?;
            pages[0].push(boxes[i]);
        }

        // Suggestions: popup size, opacity, and placement.
        let mut tracks = [HWND::default(); 3];
        for (i, &(_, label, low, high)) in SLIDERS.iter().enumerate() {
            let y = 88 + 86 * i as i32;
            pages[1].push(control(w!("STATIC"), label, 0, y, 170, 24, 0)?);
            tracks[i] = control(w!("msctls_trackbar32"), "", 0, y + 28, 430, 24, 210 + i)?;
            pages[1].push(tracks[i]);
            SendMessageW(tracks[i], TB_SETRANGE, WPARAM(1), LPARAM(((high << 16) | low) as isize));
        }
        pages[1].push(control(w!("STATIC"), "Popup position", 0, 360, 150, 24, 0)?);
        let position_combo = CreateWindowExW(Default::default(), w!("COMBOBOX"), w!(""),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(3), s(190), s(356), s(190), s(150),
            window, HMENU(ID_POSITION as *mut _), instance, None)?;
        SendMessageW(position_combo, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        for name in ["Automatic", "Above caret", "Below caret"] {
            SendMessageW(position_combo, CB_ADD, WPARAM(0), LPARAM(HSTRING::from(name).as_ptr() as isize));
        }
        pages[1].push(position_combo);

        // Shortcuts: browsing, accepting, and emoji controls.
        let add_combo = |id: usize, y: i32| -> Result<HWND> {
            let h = CreateWindowExW(Default::default(), w!("COMBOBOX"), w!(""),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(3), s(210), s(y), s(100), s(150),
                window, HMENU(id as *mut _), instance, None)?;
            SendMessageW(h, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            for name in MODIFIERS { SendMessageW(h, CB_ADD, WPARAM(0), LPARAM(HSTRING::from(name).as_ptr() as isize)); }
            Ok(h)
        };
        let browsing_box = control(w!("BUTTON"), "Enable keyboard suggestion browsing", BS_AUTOCHECKBOX, 78, 450, 24, ID_BROWSING_ENABLED)?; pages[2].push(browsing_box);
        pages[2].push(control(w!("STATIC"), "Modifier for suggestion keys", 0, 126, 180, 24, 0)?);
        let browsing_combo = add_combo(ID_MODIFIER, 122)?; pages[2].push(browsing_combo);
        pages[2].push(control(w!("STATIC"), "Keys for suggestions 1–3", 0, 166, 180, 24, 0)?);
        let suggestion_buttons = [
            control(w!("BUTTON"), "Suggestion 1", 0, 162, 86, 230, ID_SUGGESTION_KEY_1)?,
            control(w!("BUTTON"), "Suggestion 2", 0, 162, 86, 326, ID_SUGGESTION_KEY_2)?,
            control(w!("BUTTON"), "Suggestion 3", 0, 162, 86, 422, ID_SUGGESTION_KEY_3)?,
        ];
        pages[2].extend(suggestion_buttons);
        pages[2].push(control(w!("STATIC"), "Accept selected suggestion", 0, 222, 180, 24, 0)?);
        let accept_button = control(w!("BUTTON"), "", 0, 218, 130, 330, ID_ACCEPT_KEY)?; pages[2].push(accept_button);
        let accept_combo = HWND::default();
        pages[2].push(control(w!("STATIC"), "Emoji shortcut", 0, 286, 180, 24, 0)?);
        let emoji_combo = add_combo(ID_EMOJI_MODIFIER, 282)?; pages[2].push(emoji_combo);
        let emoji_key_button = control(w!("BUTTON"), "", 0, 282, 130, 330, ID_EMOJI_KEY)?; pages[2].push(emoji_key_button);
        pages[2].push(control(w!("STATIC"), "Enter accepts the highlighted suggestion by default.", 0, 346, 450, 24, 0)?);

        // Safety: Windows autocorrect and game / anti-cheat protections.
        boxes[9] = control(w!("BUTTON"), CHECKS[9].1, BS_AUTOCHECKBOX, 92, 470, 24, 10)?;
        boxes[10] = control(w!("BUTTON"), CHECKS[10].1, BS_AUTOCHECKBOX, 138, 470, 24, 11)?;
        pages[3].extend([boxes[9], boxes[10]]);
        pages[3].push(control(w!("BUTTON"), "Edit excluded apps and games", 0, 214, 250, 24, ID_EXCLUSIONS)?);
        pages[3].push(control(w!("STATIC"), "Gaming Safety cannot guarantee compatibility with every anti-cheat.", 0, 274, 460, 24, 0)?);
        pages[3].push(control(w!("STATIC"), "If a game's rules prohibit input utilities, close Native Auto Correct before playing.", 0, 310, 460, 24, 0)?);

        // Tools: dictionary, data, backup, and diagnostics actions.
        pages[4].push(control(w!("BUTTON"), "Download typo list", 0, 92, 220, 24, ID_DOWNLOAD)?);
        pages[4].push(control(w!("BUTTON"), "Open data folder", 0, 92, 220, 264, ID_FILE)?);
        pages[4].push(control(w!("BUTTON"), "Personal dictionary", 0, 144, 220, 24, ID_PERSONAL)?);
        pages[4].push(control(w!("BUTTON"), "You Suck at Typing", 0, 144, 220, 264, ID_STATS)?);
        pages[4].push(control(w!("BUTTON"), "Backup", 0, 196, 100, 24, ID_BACKUP_CREATE)?);
        pages[4].push(control(w!("BUTTON"), "Restore", 0, 196, 100, 140, ID_BACKUP_RESTORE)?);
        pages[4].push(control(w!("BUTTON"), "Start logging (new file)", 0, 260, 220, 24, ID_DIAGNOSTICS)?);
        pages[4].push(control(w!("BUTTON"), "Stop logging", 0, 260, 220, 264, ID_STOP_DIAGNOSTICS)?);
        pages[4].push(control(w!("BUTTON"), "Open logs folder", 0, 312, 220, 24, ID_LOG_FILE)?);
        let startup_box = control(w!("BUTTON"), "Run Native Auto Correct when Windows starts", BS_AUTOCHECKBOX, 370, 450, 24, ID_STARTUP_ENABLED)?;
        pages[4].push(startup_box);

        let privacy = control(w!("STATIC"), "Privacy: keystrokes are processed locally; optional word resources are downloaded only on request.", 0, 510, 500, 20, 0)?;
        let status = control(w!("STATIC"), "", 0, 538, 500, 20, 0)?;
        // Hover help keeps the pages uncluttered while explaining each setting.
        let tooltip = CreateWindowExW(
            WS_EX_TOPMOST, w!("tooltips_class32"), PCWSTR::null(),
            WS_POPUP | WINDOW_STYLE(0x03), CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT,
            window, None, instance, None
        ).unwrap_or_default();
        let mut tooltip_text = Vec::new();
        SendMessageW(tooltip, TTM_SETDELAYTIME, WPARAM(3), LPARAM(100));
        SendMessageW(tooltip, TTM_SETDELAYTIME, WPARAM(0), LPARAM(8000));
        SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, WPARAM(0), LPARAM(s(360) as isize));
        let descriptions = [
            ("Enabled", "Turns Native Auto Correct input processing on or off."),
            ("Replace misspelled words", "Automatically replaces high-confidence spelling mistakes as you type."),
            ("Show suggestions", "Shows alternative words when Native Auto Correct is unsure. Choose one with the mouse."),
            ("Auto punctuation", "Adds punctuation when you send a message if the separate send-period option is enabled."),
            ("Double space = period", "Turns typing two spaces after a word into a period followed by a space."),
            ("Auto capitalization", "Capitalizes the first word of a sentence."),
            ("Add a period when I send a message", "Adds a final period when you submit text with Enter."),
            ("Use the top suggestion for unknown words", "Uses the first suggestion when Native Auto Correct has no confident automatic correction."),
            ("Learn words when I reject a correction", "Adds words you keep after rejecting a correction to your personal dictionary."),
            ("Disable Windows built-in autocorrect", "Turns off Windows autocorrect to avoid competing replacements. Restart open apps to apply."),
            ("Strict Gaming Safety: stay suspended while anti-cheat runs", "Keeps Native Auto Correct input hooks suspended while a recognized anti-cheat process is running."),
            ("Enable keyboard suggestion browsing", "When enabled, tap the selected modifier to cycle suggestions, or press the modifier plus one of the three configured keys to choose that suggestion. When disabled, keyboard suggestion browsing and acceptance are turned off; use the mouse."),
            ("Modifier for suggestion keys", "Choose the modifier used with the three suggestion-selection keys. This also controls tap-to-cycle."),
            ("Keys for suggestions 1–3", "Set a separate key for each of the three visible suggestions. Press a button, then press the key you want to assign."),
            ("Box size", "Changes the size of the suggestion popup."),
            ("Word suggestion opacity", "Adjusts how transparent the word suggestion popup appears."),
            ("Emoji opacity", "Adjusts how transparent the emoji suggestion popup appears."),
            ("Popup position", "Chooses where the suggestion popup appears relative to the text caret."),
            ("Accept selected suggestion", "Sets the modifier used with the acceptance key. Enter accepts the highlighted suggestion by default."),
            ("Emoji shortcut", "Sets the modifier and key used to open or choose emoji suggestions."),
            ("Download typo list", "Downloads the optional expanded typo list."),
            ("Open data folder", "Opens the folder containing Native Auto Correct settings, dictionaries, and logs."),
            ("Personal dictionary", "Add, remove, import, or export words Native Auto Correct should recognize."),
            ("You Suck at Typing", "View the correction leaderboard, rejected corrections, and personal dictionary."),
            ("Backup", "Creates or updates a backup of your Native Auto Correct settings and personal data."),
            ("Restore", "Restores the saved backup, replacing current settings and personal data."),
            ("Start logging (new file)", "Starts optional input-event and performance diagnostics. Typed text is not logged."),
            ("Stop logging", "Stops diagnostics and saves the current log files."),
            ("Open logs folder", "Opens the folder containing diagnostic logs."),
            ("Run Native Auto Correct when Windows starts", "Starts Native Auto Correct automatically when you sign in to this Windows account. Turn this off to remove its startup entry."),
            ("Edit excluded apps and games", "Manage applications where Native Auto Correct should not process input."),
        ];
        for page in &pages {
            for &control in page {
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(control, &mut buf).max(0) as usize;
                if n == 0 { continue; }
                let label = String::from_utf16_lossy(&buf[..n]);
                if let Some((_, description)) = descriptions.iter().find(|(name, _)| *name == label) {
                    attach_tooltip(tooltip, window, control, description, &mut tooltip_text);
                }
            }
        }
        for (i, &track) in tracks.iter().enumerate() {
            attach_tooltip(tooltip, window, track, descriptions[14 + i].1, &mut tooltip_text);
        }
        attach_tooltip(tooltip, window, position_combo, descriptions[17].1, &mut tooltip_text);
        attach_tooltip(tooltip, window, browsing_combo, "Select the modifier used with the three suggestion keys. Tapping this modifier by itself cycles the highlighted suggestion.", &mut tooltip_text);
        for (i, button) in suggestion_buttons.iter().enumerate() {
            let help = format!("Key used with the selected modifier to choose suggestion {} directly.", i + 1);
            attach_tooltip(tooltip, window, *button, &help, &mut tooltip_text);
        }
        attach_tooltip(tooltip, window, accept_button, "Press this button, then press the key you want to use to accept the highlighted suggestion. Enter remains the default.", &mut tooltip_text);
        attach_tooltip(tooltip, window, emoji_combo, descriptions[19].1, &mut tooltip_text);
        attach_tooltip(tooltip, window, emoji_key_button, descriptions[19].1, &mut tooltip_text);
        attach_tooltip(tooltip, window, browsing_box, descriptions[10].1, &mut tooltip_text);
        let mut base_client = RECT::default();
        let _ = GetClientRect(window, &mut base_client);
        let base_client_width = (base_client.right - base_client.left).max(1);
        let mut child_layout = Vec::new();
        let mut child = GetWindow(window, GW_CHILD).unwrap_or_default();
        while !child.0.is_null() {
            let mut screen_rect = RECT::default();
            if GetWindowRect(child, &mut screen_rect).is_ok() {
                let mut corners = [
                    POINT { x: screen_rect.left, y: screen_rect.top },
                    POINT { x: screen_rect.right, y: screen_rect.bottom },
                ];
                let _ = MapWindowPoints(HWND::default(), window, &mut corners);
                let rect = RECT {
                    left: corners[0].x,
                    top: corners[0].y,
                    right: corners[1].x,
                    bottom: corners[1].y,
                };
                child_layout.push((child, rect));
            }
            child = GetWindow(child, GW_HWNDNEXT).unwrap_or_default();
        }
        SETTINGS_UI.with(|state| *state.borrow_mut() = Some(SettingsUi { tab, pages, tooltip_text, base_client_width, child_layout }));
        show_settings_page(0);
        let mut app = App {
            engine: Engine::default(),
            dict: load_dictionary(),
            checks: [true, true, true, true, true, true, false, true, true, false, false],
            sliders: [100, 100, 100],
            tracks,
            modifier: 0,
            accept_key: TAP,
            browsing_enabled: true,
            suggestion_keys: [b'1' as u16, b'2' as u16, b'3' as u16],
            suggestion_buttons,
            suggestion_capturing: None,
            combo: browsing_combo,
            key_button: HWND::default(),
            capturing: false,
            emoji_modifier: 0,
            emoji_accept_key: VK_SPACE.0,
            emoji_combo,
            emoji_key_button,
            emoji_capturing: false,
            position_combo,
            popup_position: 0,
            accept_modifier: NO_MODIFIER,
            accept_accept_key: VK_RETURN.0,
            accept_combo,
            accept_button,
            accept_capturing: false,
            tap: None,
            highlighted: None,
            release: false,
            in_flight: 0,
            replays: 0,
            swallowed_keys: HashSet::new(),
            since: Instant::now(),
            profile: Profile::open(profile::data_dir()),
            diagnostics: false,
            foreground_process: String::new(),
            anti_cheat_active: false,
            anti_cheat_scan_at: None,
            gaming_suspended: false,
            exclude: Vec::new(),
            window,
            popup,
            status,
            boxes,
            browsing_box,
            startup_box,
            run_at_startup: false,
            suggestions: Vec::new(),
            last_fg: HWND::default(),
            excluded_now: true,
        };
        app.load_settings();
        let _ = set_run_at_startup(app.run_at_startup);
        if app.diagnostics { start_diagnostics(); }
        app.save_settings();
        let _ = SetWindowTextW(status, &HSTRING::from(status_text(&app.dict)));
        APP.with(|a| *a.borrow_mut() = Some(app));

        focus::start();
        if !install_input_hooks() { return Err(windows::core::Error::from_win32()); }
        SetTimer(window, 2, 200, None);
        // Maintain topmost ordering for the suggestion popup, including over
        // shell overlays such as the Windows Search panel.
        SetTimer(window, 4, 10, None);
        tray(window, true);
        show(window);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !IsDialogMessageW(window, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        remove_input_hooks();
        Ok(())
    }
}