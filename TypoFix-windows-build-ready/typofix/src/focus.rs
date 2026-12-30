//! Background thread that asks Windows what has keyboard focus: is it a password
//! box, and where on screen is it? Kept off the hook thread because these calls can be slow.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use crate::engine::{context_of, Context};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationValuePattern,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Bumped whenever focus may have moved; a check only counts for its own epoch.
static EPOCH: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, Copy)]
struct State {
    epoch: u32,
    password: bool,
    editable: bool,
    address_bar: bool,
    context: Option<Context>,
    anchor: RECT,
}

static STATE: Mutex<State> = Mutex::new(State { epoch: 0, password: true, editable: false, address_bar: false, context: None, anchor: RECT { left: 0, top: 0, right: 0, bottom: 0 } });

pub fn invalidate() {
    EPOCH.fetch_add(1, Ordering::SeqCst);
}

/// `None` until the focused control is confirmed not to be a password box.
/// `Some(rect)` is where to put the suggestion box.
pub fn safe_anchor() -> Option<RECT> {
    let s = *STATE.lock().ok()?;
    (s.epoch == EPOCH.load(Ordering::SeqCst) && !s.password).then_some(s.anchor)
}

/// What precedes the cursor, if the current check could read it.
pub fn context() -> Option<Context> {
    let s = *STATE.lock().ok()?;
    s.context.filter(|_| s.epoch == EPOCH.load(Ordering::SeqCst) && !s.password)
}

/// True only when UI Automation identified the focused control as an editable text/value field.
pub fn is_editable() -> bool {
    STATE.lock().map(|s| s.epoch == EPOCH.load(Ordering::SeqCst) && !s.password && s.editable).unwrap_or(false)
}

pub fn is_address_bar() -> bool {
    STATE.lock().map(|s| s.epoch == EPOCH.load(Ordering::SeqCst) && s.address_bar).unwrap_or(false)
}

pub fn is_password() -> bool {
    STATE.lock().map(|s| s.epoch == EPOCH.load(Ordering::SeqCst) && s.password).unwrap_or(true)
}

/// The few characters before the cursor. They are classified at once and dropped.
unsafe fn text_before(el: &IUIAutomationElement) -> Option<String> {
    let pattern = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
    let selection = pattern.GetSelection().ok()?;
    if selection.Length().ok()? < 1 {
        return None;
    }
    let range = selection.GetElement(0).ok()?.Clone().ok()?;
    range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &range, TextPatternRangeEndpoint_Start).ok()?;
    range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -4).ok()?;
    Some(range.GetText(8).ok()?.to_string())
}

unsafe fn caret_rect() -> Option<RECT> {
    let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
    GetGUIThreadInfo(thread, &mut info).ok()?;
    if info.hwndCaret.0.is_null() || info.rcCaret.bottom <= info.rcCaret.top {
        return None;
    }
    let mut a = POINT { x: info.rcCaret.left, y: info.rcCaret.top };
    let mut b = POINT { x: info.rcCaret.right, y: info.rcCaret.bottom };
    let _ = ClientToScreen(info.hwndCaret, &mut a);
    let _ = ClientToScreen(info.hwndCaret, &mut b);
    Some(RECT { left: a.x, top: a.y, right: b.x, bottom: b.y })
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
            return; // state stays "password", so nothing is ever changed
        };
        loop {
            let epoch = EPOCH.load(Ordering::SeqCst);
            let mut state = State { epoch, password: true, editable: false, address_bar: false, context: None, anchor: RECT::default() };
            if let Ok(el) = uia.GetFocusedElement() {
                state.password = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(true);
                let has_text = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).is_ok();
                let value_pattern = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok();
                state.editable = !state.password && (has_text || value_pattern.is_some());
                // Browser address bars expose recognizable UIA automation IDs,
                // names, or native class names. Match narrowly so ordinary web
                // page text fields remain enabled.
                let automation_id = el.CurrentAutomationId().map(|v| v.to_string().to_lowercase()).unwrap_or_default();
                let class_name = el.CurrentClassName().map(|v| v.to_string().to_lowercase()).unwrap_or_default();
                let name = el.CurrentName().map(|v| v.to_string().to_lowercase()).unwrap_or_default();
                state.address_bar = [
                    "address and search bar", "address bar", "search or enter address",
                    "address and search", "omnibox",
                ].iter().any(|needle| name.contains(needle))
                    || [
                        "addresseditbox", "omnibox", "urlbar-input", "location",
                    ].iter().any(|needle| automation_id.contains(needle))
                    || [
                        "chrome_omniboxview", "omniboxview", "urlbar-input",
                    ].iter().any(|needle| class_name.contains(needle));
                state.context = text_before(&el).map(|t| context_of(&t)).or_else(|| {
                    let value = value_pattern?.CurrentValue().ok()?;
                    value.to_string().trim().is_empty().then_some(Context::Start)
                });
                // Caret if the app has one, otherwise the chat box itself.
                state.anchor = caret_rect().or_else(|| el.CurrentBoundingRectangle().ok()).unwrap_or_default();
            }
            if let Ok(mut s) = STATE.lock() {
                *s = state;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    });
}
