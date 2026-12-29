//! Native Windows tray icon.
//!
//! The tray lives in a message-only window on a dedicated thread. The shared
//! egui close path hides the GUI window while close-to-tray is enabled; the
//! tray Exit command raises `FORCE_EXIT` so it still quits. Minimizing is
//! intentionally left alone: it keeps the taskbar button.

use std::mem::size_of;
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, HICON, HWND_MESSAGE, IDI_APPLICATION,
    IsWindow, LoadIconW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE,
    WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP, WNDCLASS_STYLES, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::PCWSTR;

use super::{Action, language, push_action, snapshot, tray_tooltip};
use crate::i18n::{Key, Lang};
use crate::platform::wide;

const WINDOW_TITLE: &str = "V-AutoClicker";
const TRAY_CLASS: &str = "V-AutoClickerTray";
const TRAY_ID: u32 = 1;
const TRAY_CALLBACK: u32 = WM_APP + 1;
const MENU_SHOW: usize = 1;
const MENU_EXIT: usize = 2;
const MENU_TOGGLE: usize = 3;
const MENU_PAUSE: usize = 4;
const MENU_PROFILE_BASE: usize = 100;

struct WinState {
    id: u64,
    hwnd: isize,
}

static STATE: Mutex<Option<WinState>> = Mutex::new(None);

pub struct Tray {
    id: u64,
    handle: Option<thread::JoinHandle<()>>,
}

impl Tray {
    pub fn start(_ctx: egui::Context, _lang: Lang, id: u64) -> Result<Self> {
        {
            let mut state = STATE.lock().unwrap();
            if state.is_some() {
                bail!("the tray icon is already running");
            }
            *state = Some(WinState { id, hwnd: 0 });
        }
        super::register_active(id);

        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-tray".to_string())
            .spawn(move || {
                if let Err(error) = run(sender, id) {
                    super::log_error(format!("tray thread: {error:#}"));
                }
            });
        let handle = match spawned {
            Ok(handle) => handle,
            Err(error) => {
                clear_state(id);
                super::log_error(format!("could not start the tray thread: {error}"));
                return Err(error.into());
            }
        };

        match receiver.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(hwnd)) => Ok(Self {
                id: id_of(hwnd, id),
                handle: Some(handle),
            }),
            Ok(Err(error)) => {
                let _ = handle.join();
                clear_state(id);
                super::log_error(format!("tray start: {error:#}"));
                Err(error)
            }
            Err(error) => {
                clear_state(id);
                super::log_error(format!("tray start timed out: {error}"));
                bail!("the tray icon did not start")
            }
        }
    }
}

fn id_of(_hwnd: isize, id: u64) -> u64 {
    id
}

impl Drop for Tray {
    fn drop(&mut self) {
        let hwnd = STATE
            .lock()
            .unwrap()
            .as_ref()
            .filter(|state| state.id == self.id)
            .map(|state| state.hwnd);
        if let Some(hwnd) = hwnd.filter(|hwnd| *hwnd != 0) {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        // Wait for the tray thread to remove the notification icon before the
        // GUI can exit or start a replacement tray.
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        clear_state(self.id);
    }
}

/// Only the owning tray thread may clear the global state: a quick
/// disable/enable sequence can start a new tray before the old thread exits.
fn clear_state(id: u64) {
    let mut state = STATE.lock().unwrap();
    if state.as_ref().is_some_and(|state| state.id == id) {
        *state = None;
    }
}

pub(super) fn language_changed() {
    update_tooltip();
}

pub(super) fn snapshot_changed() {
    update_tooltip();
}

type StartResult = std::result::Result<isize, anyhow::Error>;

fn run(sender: mpsc::Sender<StartResult>, id: u64) -> Result<()> {
    let class_name = wide(TRAY_CLASS);
    let module = unsafe { GetModuleHandleW(None) }?;

    let class = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(window_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: HINSTANCE(module.0),
        hIcon: load_app_icon(),
        hCursor: Default::default(),
        hbrBackground: HBRUSH::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
    };

    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        let error = std::io::Error::last_os_error();
        let already_exists = error.raw_os_error() == Some(ERROR_CLASS_ALREADY_EXISTS.0 as i32);
        if !already_exists {
            clear_state(id);
            let message = format!("RegisterClassW failed: {error}");
            super::log_error(&message);
            let _ = sender.send(Err(anyhow::anyhow!(message)));
            return Ok(());
        }
    }

    let created = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
    };

    let hwnd = match created {
        Ok(hwnd) => hwnd,
        Err(error) => {
            clear_state(id);
            let message = format!("CreateWindowExW failed: {error}");
            super::log_error(&message);
            let _ = sender.send(Err(anyhow::anyhow!(message)));
            return Ok(());
        }
    };

    let data = notify_data(hwnd);
    if unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.0 == 0 {
        let error = std::io::Error::last_os_error();
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        clear_state(id);
        let message = format!("Shell_NotifyIconW failed: {error}");
        super::log_error(&message);
        let _ = sender.send(Err(anyhow::anyhow!(message)));
        return Ok(());
    }

    if let Some(state) = STATE.lock().unwrap().as_mut() {
        if state.id == id {
            state.hwnd = hwnd.0 as isize;
        }
    }
    let _ = sender.send(Ok(hwnd.0 as isize));

    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    let data = notify_data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
    clear_state(id);
    Ok(())
}

fn load_app_icon() -> HICON {
    if let Ok(module) = unsafe { GetModuleHandleW(None) } {
        // winresource embeds the application icon as resource id 1.
        if let Ok(icon) = unsafe {
            LoadIconW(
                Some(HINSTANCE(module.0)),
                PCWSTR(std::ptr::without_provenance(1)),
            )
        } {
            if !icon.is_invalid() {
                return icon;
            }
        }
    }

    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
}

fn update_tooltip() {
    let hwnd = STATE.lock().unwrap().as_ref().map(|state| state.hwnd);
    let Some(hwnd) = hwnd.filter(|hwnd| *hwnd != 0) else {
        return;
    };
    let data = notify_data(HWND(hwnd as *mut _));
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    };
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY_CALLBACK;
    data.hIcon = load_app_icon();

    let tip_text = tray_tooltip(language(), &snapshot());
    let tip: Vec<u16> = tip_text.encode_utf16().collect();
    let length = tip.len().min(data.szTip.len() - 1);
    data.szTip[..length].copy_from_slice(&tip[..length]);
    data
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        TRAY_CALLBACK => {
            match lparam.0 as u32 & 0xffff {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => super::show_window(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                MENU_SHOW => super::show_window(),
                MENU_EXIT => super::exit_app(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let data = notify_data(hwnd);
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn show_menu(hwnd: HWND) {
    let lang = language();
    let snapshot = snapshot();
    let show = wide(crate::i18n::tr(lang, Key::TrayShow));
    let exit = wide(crate::i18n::tr(lang, Key::TrayExit));
    let toggle_key = if snapshot.running {
        Key::TrayStop
    } else {
        Key::TrayStart
    };
    let toggle = wide(crate::i18n::tr(lang, toggle_key));
    let pause_key = if snapshot.paused {
        Key::TrayResume
    } else {
        Key::TrayPause
    };
    let pause = wide(crate::i18n::tr(lang, pause_key));
    let profiles_title = wide(crate::i18n::tr(lang, Key::TrayProfiles));

    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        // Starting needs a live daemon; stopping is always offered while a
        // session runs, even if the last status update went stale.
        let toggle_flags = if snapshot.online || snapshot.running {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, toggle_flags, MENU_TOGGLE, PCWSTR(toggle.as_ptr()));

        let pause_flags = if snapshot.paused {
            if snapshot.online {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            }
        } else if snapshot.online && snapshot.running {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, pause_flags, MENU_PAUSE, PCWSTR(pause.as_ptr()));

        if let Ok(profiles) = CreatePopupMenu() {
            for (index, item) in snapshot.profiles.iter().enumerate() {
                let label = wide(&item.label);
                let flags = if item.key == snapshot.active {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                let _ = AppendMenuW(
                    profiles,
                    flags,
                    MENU_PROFILE_BASE + index,
                    PCWSTR(label.as_ptr()),
                );
            }
            let profiles_flags = if snapshot.profiles.is_empty() {
                MF_POPUP | MF_GRAYED
            } else {
                MF_POPUP
            };
            let _ = AppendMenuW(
                menu,
                profiles_flags,
                profiles.0 as usize,
                PCWSTR(profiles_title.as_ptr()),
            );
        }

        let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, PCWSTR(show.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, PCWSTR(exit.as_ptr()));

        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // Without foreground ownership the menu does not close when the user
        // clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        // Let the shell finish the menu loop so the next right click opens the
        // tray menu instead of being swallowed by the stale modal loop.
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));

        let command = command.0 as usize;
        if command >= MENU_PROFILE_BASE {
            if let Some(item) = snapshot.profiles.get(command - MENU_PROFILE_BASE) {
                push_action(Action::Profile(item.key.clone()));
            }
            return;
        }

        match command {
            MENU_TOGGLE => push_action(Action::Toggle),
            MENU_PAUSE => push_action(if snapshot.paused {
                Action::Resume
            } else {
                Action::Pause
            }),
            MENU_SHOW => super::show_window(),
            MENU_EXIT => super::exit_app(),
            _ => {}
        }
    }
}

fn find_gui_window() -> Option<HWND> {
    let title = wide(WINDOW_TITLE);
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())).ok() }
}

pub(super) fn show_window() {
    let hwnd = find_gui_window();
    if let Some(hwnd) = hwnd {
        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

pub(super) fn force_close() {
    if let Some(hwnd) = find_gui_window() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
