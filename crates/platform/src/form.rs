//! The settings window: standard controls, a preview window and one message loop.
//!
//! The window procedure only re-posts button clicks. The handler runs in the loop of
//! [`run_form`] as ordinary code, so it needs no shared state and is never re-entered.

use std::cell::{Cell, RefCell};
use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, COLOR_BTNFACE, COLOR_HIGHLIGHT, CreateFontW, DEFAULT_CHARSET, DeleteObject,
    FW_NORMAL, HBRUSH, HFONT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, CB_ADDSTRING,
    CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
    DispatchMessageW, ES_AUTOHSCROLL, FindWindowW, GetDlgItem, GetDlgItemTextW, GetMessageW,
    HWND_TOPMOST, IDC_ARROW, IDCANCEL, IDI_APPLICATION, IDOK, IsChild, IsDialogMessageW, IsIconic,
    LoadCursorW, LoadIconW, MSG, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassW,
    SW_HIDE, SW_RESTORE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SendMessageW, SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DPICHANGED, WM_LBUTTONUP,
    WM_SETFONT, WNDCLASSW, WNDPROC, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_GROUP, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::app_loop::OwnedWindow;
use crate::tray::Tray;
use crate::{Rect, wide};

/// The fixed texts of the window, in the language the caller chose.
/// `&` marks the Alt shortcut.
pub struct FormLabels {
    pub enabled: &'static str,
    pub position: &'static str,
    /// Row-major from the top left.
    pub anchors: [&'static str; 9],
    pub offset_x: &'static str,
    pub offset_y: &'static str,
    pub monitor: &'static str,
    pub preview: &'static str,
    pub test: &'static str,
    pub save: &'static str,
    pub close: &'static str,
    /// Status line while the preview is shown.
    pub close_preview: &'static str,
}

/// What the window shows. Offsets are the text as typed; the handler validates it.
pub struct FormValues {
    pub enabled: bool,
    /// 0..9, row-major from the top left.
    pub anchor: usize,
    pub offset_x: String,
    pub offset_y: String,
    /// Index into the monitor labels.
    pub monitor: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormAction {
    Save,
    Preview,
    TestNotification,
}

// A Rust enum can carry data per variant, like a Java sealed interface with records.
pub enum FormReply {
    Status(String),
    /// Show the preview window at this rectangle (physical pixels).
    Preview(Rect),
    /// Show a notification from a temporary tray icon.
    Notify {
        title: String,
        text: String,
    },
}

/// Identifies the settings window to a second instance, in any display language.
const FORM_CLASS: &str = "custom-windows-message.settings";

/// A button click; `wparam` is the control id.
const ACTION: u32 = WM_APP + 1;
/// Mouse input on the temporary tray icon; ignored.
const TRAY_MESSAGE: u32 = WM_APP + 2;

// IDOK and IDCANCEL are what `IsDialogMessageW` sends for Enter and Esc.
const SAVE: i32 = IDOK;
const CLOSE: i32 = IDCANCEL;
const PREVIEW: i32 = 3;
const TEST: i32 = 4;
const ENABLED: i32 = 5;
const OFFSET_X: i32 = 6;
const OFFSET_Y: i32 = 7;
const MONITOR: i32 = 8;
const STATUS: i32 = 9;
/// The nine position buttons are `ANCHOR..ANCHOR + 9`.
const ANCHOR: i32 = 10;
const LABEL: i32 = 20;

/// Static control style that shows `&` literally.
const SS_NOPREFIX: u32 = 0x80;

const FORM_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
/// Client size at 96 DPI.
const CLIENT: (i32, i32) = (380, 272);

struct Control {
    id: i32,
    class: &'static str,
    style: u32,
    /// x, y, width, height at 96 DPI.
    at: [i32; 4],
}

const fn control(id: i32, class: &'static str, style: u32, at: [i32; 4]) -> Control {
    Control {
        id,
        class,
        style,
        at,
    }
}

/// A position button: too narrow to show its text, which screen readers still read.
const fn anchor(index: i32) -> Control {
    let group = if index == 0 { WS_GROUP } else { 0 };
    let at = [108 + index % 3 * 34, 40 + index / 3 * 24, 16, 20];
    let style = BS_AUTORADIOBUTTON as u32 | group;
    control(ANCHOR + index, "BUTTON", style, at)
}

/// The text of the control `id`; empty for inputs and the status line.
fn label(id: i32, labels: &FormLabels) -> &'static str {
    match id {
        ENABLED => labels.enabled,
        LABEL => labels.position,
        id if id == LABEL + 1 => labels.offset_x,
        id if id == LABEL + 2 => labels.offset_y,
        id if id == LABEL + 3 => labels.monitor,
        PREVIEW => labels.preview,
        TEST => labels.test,
        SAVE => labels.save,
        CLOSE => labels.close,
        // An id below `ANCHOR` wraps to a huge index, which `get` rejects.
        _ => labels
            .anchors
            .get((id - ANCHOR) as usize)
            .copied()
            .unwrap_or_default(),
    }
}

const CHECKBOX: u32 = BS_AUTOCHECKBOX as u32 | WS_TABSTOP | WS_GROUP;
const EDIT: u32 = ES_AUTOHSCROLL as u32 | WS_TABSTOP;
const COMBO: u32 = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | WS_TABSTOP;
const BUTTON: u32 = WS_TABSTOP;
const DEFAULT_BUTTON: u32 = BS_DEFPUSHBUTTON as u32 | WS_TABSTOP;

/// Creation order is the Tab order; each label precedes its input.
#[rustfmt::skip]
const CONTROLS: [Control; 22] = [
    control(ENABLED, "BUTTON", CHECKBOX, [12, 12, 200, 20]),
    control(LABEL, "STATIC", WS_GROUP, [12, 42, 92, 20]),
    anchor(0),
    anchor(1),
    anchor(2),
    anchor(3),
    anchor(4),
    anchor(5),
    anchor(6),
    anchor(7),
    anchor(8),
    control(LABEL + 1, "STATIC", WS_GROUP, [12, 123, 92, 20]),
    control(OFFSET_X, "EDIT", EDIT, [108, 120, 68, 23]),
    control(LABEL + 2, "STATIC", 0, [192, 123, 92, 20]),
    control(OFFSET_Y, "EDIT", EDIT, [288, 120, 68, 23]),
    control(LABEL + 3, "STATIC", 0, [12, 156, 92, 20]),
    // The height of a combo box includes its drop-down list.
    control(MONITOR, "COMBOBOX", COMBO, [108, 152, 248, 200]),
    control(STATUS, "STATIC", SS_NOPREFIX, [12, 184, 356, 48]),
    control(PREVIEW, "BUTTON", BUTTON | WS_GROUP, [12, 236, 96, 26]),
    control(TEST, "BUTTON", BUTTON, [114, 236, 104, 26]),
    control(SAVE, "BUTTON", DEFAULT_BUTTON, [224, 236, 68, 26]),
    control(CLOSE, "BUTTON", BUTTON, [296, 236, 72, 26]),
];

thread_local! {
    // Replaced on DPI changes, which arrive in the window procedure.
    static FONT: RefCell<Option<Font>> = const { RefCell::new(None) };
    // The control to give the focus back to when the window is activated again.
    static FOCUS: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Shows the settings window and returns when it is closed.
/// `status` is the initial text of the status line.
pub fn run_form(
    title: &str,
    labels: &'static FormLabels,
    monitor_labels: &[String],
    initial: FormValues,
    status: &str,
    mut handler: impl FnMut(FormAction, &FormValues) -> FormReply + 'static,
) -> io::Result<()> {
    let class = FORM_CLASS;
    register(class, Some(form_proc), COLOR_BTNFACE);
    // Destroying the form also destroys its controls.
    let form = OwnedWindow(create(class, title, FORM_STYLE, 0, null_mut(), 0)?);
    for c in &CONTROLS {
        let style = WS_CHILD | WS_VISIBLE | c.style;
        let ex_style = if c.class == "EDIT" {
            WS_EX_CLIENTEDGE
        } else {
            0
        };
        create(c.class, label(c.id, labels), style, ex_style, form.0, c.id)?;
    }
    let preview_class = "custom-windows-message.preview";
    register(preview_class, Some(preview_proc), COLOR_HIGHLIGHT);
    // Hidden until the first preview.
    let preview = OwnedWindow(create(
        preview_class,
        "",
        WS_POPUP | WS_BORDER,
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        null_mut(),
        0,
    )?);

    fill(form.0, monitor_labels, &initial);
    set_text(item(form.0, STATUS), status);
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(form.0) };
    resize(form.0, dpi);
    layout(form.0, dpi);
    FOCUS.set(item(form.0, ENABLED));
    // SAFETY: our own windows.
    unsafe {
        ShowWindow(form.0, SW_SHOWNORMAL);
        SetForegroundWindow(form.0);
        SetFocus(FOCUS.get());
    }

    // Created on the first test; removing the icon also removes its notification.
    let mut tray: Option<Tray> = None;
    let mut msg = MSG::default();
    let result = loop {
        // SAFETY: `msg` is a valid out pointer. Blocks until there is a message.
        match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
            0 => break Ok(()),
            -1 => break Err(io::Error::last_os_error()),
            _ => {}
        }
        if msg.hwnd == form.0 && msg.message == ACTION {
            let action = match msg.wParam as i32 {
                SAVE => FormAction::Save,
                PREVIEW => FormAction::Preview,
                TEST => FormAction::TestNotification,
                _ => continue,
            };
            let line = match handler(action, &read(form.0)) {
                FormReply::Status(text) => text,
                FormReply::Preview(rect) => {
                    show_preview(preview.0, rect);
                    labels.close_preview.to_string()
                }
                FormReply::Notify { title: head, text } => {
                    let icon = tray.get_or_insert_with(|| {
                        let icon = Tray::new(form.0, TRAY_MESSAGE, title);
                        icon.add();
                        icon
                    });
                    icon.notify(&head, &text);
                    String::new()
                }
            };
            set_text(item(form.0, STATUS), &line);
            continue;
        }
        // Tab, Enter, Esc, arrow keys and Alt shortcuts.
        // SAFETY: `msg` was just filled and the form is alive.
        if unsafe { IsDialogMessageW(form.0, &msg) } != 0 {
            continue;
        }
        // SAFETY: `msg` was just filled by GetMessageW.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    };

    drop(tray); // before its window
    drop(preview);
    drop(form);
    FONT.set(None);
    FOCUS.set(null_mut());
    result
}

/// Brings the settings window of another instance to the front. Best effort: does
/// nothing if there is no window yet, and Windows may refuse the foreground change.
pub fn focus_form() {
    let class = wide(FORM_CLASS);
    // SAFETY: `class` is NUL-terminated; a null title matches any window.
    let form = unsafe { FindWindowW(class.as_ptr(), null()) };
    if form.is_null() {
        return;
    }
    // SAFETY: plain query; a window that has closed meanwhile is just rejected.
    if unsafe { IsIconic(form) } != 0 {
        // SAFETY: only changes the show state; a stale handle is rejected.
        unsafe { ShowWindow(form, SW_RESTORE) };
    }
    // SAFETY: a stale handle is rejected.
    unsafe { SetForegroundWindow(form) };
}

/// A failure (including "already registered") shows up in `CreateWindowExW`.
fn register(class: &str, procedure: WNDPROC, color: i32) {
    let class = wide(class);
    // SAFETY: a null name returns the handle of the running exe.
    let instance = unsafe { GetModuleHandleW(null()) };
    // SAFETY: a null instance loads a shared system icon.
    let icon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
    // SAFETY: a null instance loads a shared system cursor.
    let cursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    let definition = WNDCLASSW {
        lpfnWndProc: procedure,
        hInstance: instance,
        hIcon: icon,
        hCursor: cursor,
        // The documented way to use a system color as the background brush.
        hbrBackground: (color + 1) as usize as HBRUSH,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: `definition` and the class name it points to are valid for the call.
    unsafe { RegisterClassW(&definition) };
}

/// Creates a window of zero size; it is placed afterwards. The caller owns a
/// top-level window, the parent owns a child.
fn create(
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    parent: HWND,
    id: i32,
) -> io::Result<HWND> {
    let (class, text) = (wide(class), wide(text));
    let at = if parent.is_null() { CW_USEDEFAULT } else { 0 };
    // SAFETY: a null name returns the handle of the running exe.
    let instance = unsafe { GetModuleHandleW(null()) };
    // SAFETY: both strings are NUL-terminated. For a child window the menu argument
    // is its control id.
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class.as_ptr(),
            text.as_ptr(),
            style,
            at,
            at,
            0,
            0,
            parent,
            id as usize as _,
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(hwnd)
}

/// Null for an unknown id, which the calls made with it ignore.
fn item(form: HWND, id: i32) -> HWND {
    // SAFETY: plain query.
    unsafe { GetDlgItem(form, id) }
}

fn send(control: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: only used on our own controls, with parameters that are plain numbers
    // or pointers that outlive this synchronous call.
    unsafe { SendMessageW(control, message, wparam, lparam) }
}

fn set_text(window: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: `text` is NUL-terminated and copied by the call.
    unsafe { SetWindowTextW(window, text.as_ptr()) };
}

fn fill(form: HWND, monitor_labels: &[String], values: &FormValues) {
    let enabled = usize::from(values.enabled);
    send(item(form, ENABLED), BM_SETCHECK, enabled, 0);
    // An auto radio button also takes over the group's tab stop when checked.
    let anchor = values.anchor.min(8) as i32;
    send(item(form, ANCHOR + anchor), BM_SETCHECK, 1, 0);
    for (id, text) in [(OFFSET_X, &values.offset_x), (OFFSET_Y, &values.offset_y)] {
        // Longer than any valid value, shorter than the buffer in `read`.
        send(item(form, id), EM_SETLIMITTEXT, 8, 0);
        set_text(item(form, id), text);
    }
    let combo = item(form, MONITOR);
    for label in monitor_labels {
        let label = wide(label);
        send(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
    }
    send(combo, CB_SETCURSEL, values.monitor, 0);
}

fn read(form: HWND) -> FormValues {
    let checked = |id| send(item(form, id), BM_GETCHECK, 0, 0) == 1;
    let text = |id| {
        let mut buffer = [0u16; 16];
        // SAFETY: a control of our own window; the buffer is valid for its length.
        let len = unsafe { GetDlgItemTextW(form, id, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(buffer.get(..len as usize).unwrap_or_default())
    };
    // -1 (no selection) cannot happen in a drop-down list that was given one.
    let monitor = send(item(form, MONITOR), CB_GETCURSEL, 0, 0);
    FormValues {
        enabled: checked(ENABLED),
        anchor: (0..9).find(|i| checked(ANCHOR + i)).unwrap_or(0) as usize,
        offset_x: text(OFFSET_X),
        offset_y: text(OFFSET_Y),
        monitor: usize::try_from(monitor).unwrap_or(0),
    }
}

fn scale(length: i32, dpi: u32) -> i32 {
    length * dpi as i32 / 96
}

/// Sizes the window so that its client area is `CLIENT` at `dpi`.
fn resize(form: HWND, dpi: u32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale(CLIENT.0, dpi),
        bottom: scale(CLIENT.1, dpi),
    };
    // SAFETY: `rect` is a valid in/out pointer.
    unsafe { AdjustWindowRectExForDpi(&mut rect, FORM_STYLE, 0, 0, dpi) };
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: our own window.
    unsafe { SetWindowPos(form, null_mut(), 0, 0, width, height, flags) };
}

/// Places the controls and gives them a font for `dpi`.
fn layout(form: HWND, dpi: u32) {
    let font = Font::new(dpi);
    for c in &CONTROLS {
        let control = item(form, c.id);
        let [x, y, width, height] = c.at.map(|v| scale(v, dpi));
        // SAFETY: our own control.
        unsafe { MoveWindow(control, x, y, width, height, 1) };
        send(control, WM_SETFONT, font.0 as WPARAM, 1);
    }
    // The old font is deleted only now that no control uses it.
    FONT.replace(Some(font));
}

fn show_preview(preview: HWND, rect: Rect) {
    let (width, height) = (rect.width(), rect.height());
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: our own window.
    unsafe {
        SetWindowPos(
            preview,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            width,
            height,
            flags,
        )
    };
}

unsafe extern "system" fn form_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // High word 0: a button click, or Enter / Esc.
        WM_COMMAND if wparam >> 16 == 0 => {
            let id = (wparam & 0xFFFF) as i32;
            if id == CLOSE {
                // SAFETY: no preconditions.
                unsafe { PostQuitMessage(0) };
            } else if matches!(id, SAVE | PREVIEW | TEST) {
                // SAFETY: posts plain numbers to our own window.
                unsafe { PostMessageW(hwnd, ACTION, id as WPARAM, 0) };
            }
            0
        }
        // Not forwarded: `run_form` destroys the window after the loop ends.
        WM_CLOSE => {
            // SAFETY: no preconditions.
            unsafe { PostQuitMessage(0) };
            0
        }
        // A dialog box remembers its focused control by itself; a window does not.
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) as u32 == WA_INACTIVE {
                // SAFETY: plain query.
                let focus = unsafe { GetFocus() };
                // SAFETY: plain query.
                if unsafe { IsChild(hwnd, focus) } != 0 {
                    FOCUS.set(focus);
                }
            } else {
                // SAFETY: a child of ours, or null which just removes the focus.
                unsafe { SetFocus(FOCUS.get()) };
            }
            0
        }
        WM_DPICHANGED => {
            // SAFETY: for this message `lparam` points to the suggested rectangle.
            let to = unsafe { *(lparam as *const RECT) };
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: our own window.
            unsafe { SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, flags) };
            layout(hwnd, (wparam & 0xFFFF) as u32);
            0
        }
        // SAFETY: forwards the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe extern "system" fn preview_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Hidden, not destroyed: the next preview reuses it.
        WM_LBUTTONUP => {
            // SAFETY: our own window.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        // SAFETY: forwards the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

struct Font(HFONT);

impl Font {
    /// 9 pt Segoe UI. A null handle on failure makes controls use the system font.
    fn new(dpi: u32) -> Font {
        let face = wide("Segoe UI");
        // SAFETY: `face` is NUL-terminated.
        Font(unsafe {
            CreateFontW(
                -scale(12, dpi),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                face.as_ptr(),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: created by CreateFontW and deleted only here.
        unsafe { DeleteObject(self.0 as _) };
    }
}
