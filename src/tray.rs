//! The sign-in process owns the tray icon. Only a running game needs the engine.
use super::*;
use std::process::{Child, Command};
use windows_sys::Win32::UI::Shell::NIM_MODIFY;
const CLASS: &str = "BobAI.Tray";
const EVENT: u32 = WM_APP + 42;
pub const PAUSE: u32 = WM_APP + 43;
pub const CENTRE: &str = "BobAI  •  Control centre";

pub fn singleton(name: &str) -> Result<bool> {
    unsafe {
        // Retain the kernel handle until process exit.
        let h = CreateMutexW(null(), 0, wide(name).as_ptr());
        ensure!(!h.is_null(), "Cannot create BobAI session");
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return Ok(false);
        }
        Ok(true)
    }
}
pub fn focus_centre() {
    unsafe {
        let h = FindWindowW(null(), wide(CENTRE).as_ptr());
        if !h.is_null() {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }
}
fn host() -> HWND {
    unsafe { FindWindowW(wide(CLASS).as_ptr(), null()) }
}
pub fn status() -> String {
    let h = host();
    if h.is_null() {
        return "Tracker off".into();
    }
    let mut buf = [0; 64];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), 64) };
    String::from_utf16_lossy(&buf[..n as usize])
}
pub fn control() {
    let h = host();
    if h.is_null() {
        let _ = launch("wait-game");
    } else {
        unsafe {
            PostMessageW(h, PAUSE, 0, 0);
        }
    }
}
unsafe fn overlay(child: &Child) -> HWND {
    let h = FindWindowW(wide("BobAiRustUI").as_ptr(), wide("BobAI Rust").as_ptr());
    let mut id = 0;
    GetWindowThreadProcessId(h, &mut id);
    if id == child.id() { h } else { null_mut() }
}

// High contrast crescent and pause glyphs at small taskbar sizes.
unsafe fn glyph(moon: bool) -> HICON {
    let mut pixels = [0u32; 32 * 32];
    for y in 0..32i32 {
        for x in 0..32i32 {
            let lit = if moon {
                (x - 15).pow(2) + (y - 16).pow(2) <= 196 && (x - 21).pow(2) + (y - 11).pow(2) > 144
            } else {
                (6..26).contains(&y) && ((6..13).contains(&x) || (19..26).contains(&x))
            };
            if lit {
                pixels[(32 * y + x) as usize] = if moon { 0xffafbbff } else { 0xffffc555 };
            }
        }
    }
    CreateIcon(
        GetModuleHandleW(null()),
        32,
        32,
        1,
        32,
        [0u8; 128].as_ptr(),
        pixels.as_ptr().cast(),
    )
}
pub fn run() -> Result<()> {
    if !singleton("Local\\BobAI.Tray")? {
        return Ok(());
    }
    unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: class.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..std::mem::zeroed()
        };
        ensure!(RegisterClassW(&wc) != 0, "Cannot register BobAI tray");
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        ensure!(
            !h.is_null() && SetTimer(h, 1, 3000, None) != 0,
            "Cannot start BobAI tray"
        );
        let mut icon: NOTIFYICONDATAW = std::mem::zeroed();
        icon.cbSize = std::mem::size_of_val(&icon) as u32;
        icon.hWnd = h;
        icon.uID = 1;
        icon.uCallbackMessage = EVENT;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        let moon = glyph(true);
        let pause = glyph(false);
        let active = app_icon(GetSystemMetrics(SM_CXSMICON));
        let restored = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let game = wide("Hearthstone");
        let mut worker: Option<Child> = None;
        let mut paused = false;
        let mut previous = "";
        let mut added = false;
        let mut missing = 0;
        let mut stopping = false;
        let mut failed = false;
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let playing = !FindWindowW(null(), game.as_ptr()).is_null();
            if let Some(c) = worker.as_mut()
                && let Some(code) = c.try_wait()?
            {
                if !stopping && code.success() {
                    break;
                }
                failed = !stopping;
                worker = None;
                stopping = false;
                paused = false;
            }
            if !playing {
                failed = false;
            }
            if playing && worker.is_none() && !failed {
                match Command::new(env::current_exe()?.with_file_name("bobai-overlay.exe"))
                    .arg("game-worker")
                    .args(env::args_os().skip(2))
                    .spawn()
                {
                    Ok(c) => worker = Some(c),
                    Err(_) => failed = true,
                }
            }
            let win = worker.as_ref().map_or(null_mut(), |c| overlay(c));
            if playing {
                missing = 0;
            } else if msg.message == WM_TIMER {
                missing += 1;
            }
            // Allow the last log writes and a brief recreation of the game window.
            if missing >= 3 && !win.is_null() && !stopping {
                stopping = PostMessageW(win, WM_CLOSE, 0, 0) != 0;
            }
            let (label, detail, picture) = if failed {
                ("Tracker error", "Right-click to retry", pause)
            } else if worker.is_none() {
                ("Sleeping", "Wakes when Hearthstone opens", moon)
            } else if stopping || !playing {
                ("Finishing", "Saving game history", moon)
            } else if win.is_null() {
                ("Starting", "Loading the tracker", active)
            } else if paused {
                ("Overlay paused", "Still recording games", pause)
            } else {
                ("Tracking", "Hearthstone open", active)
            };
            if previous != label || !added {
                SetWindowTextW(h, wide(label).as_ptr());
                icon.hIcon = if picture.is_null() { active } else { picture };
                let tip = wide(&format!(
                    "BobAI · {label}\n{detail}\nClick for Control centre"
                ));
                icon.szTip.fill(0);
                icon.szTip[..tip.len()].copy_from_slice(&tip);
                added = Shell_NotifyIconW(if added { NIM_MODIFY } else { NIM_ADD }, &icon) != 0;
                previous = label;
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            let mut toggle = msg.message == PAUSE;
            if msg.message == EVENT {
                match msg.lParam as u32 {
                    WM_LBUTTONUP => {
                        let _ = launch("centre");
                    }
                    WM_RBUTTONUP => {
                        let mut pt = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pt);
                        SetForegroundWindow(h);
                        let mut items =
                            vec![format!("{label} · {detail}"), "Open Control centre".into()];
                        if failed {
                            items.push("Retry tracker".into());
                        } else if label == "Tracking" || paused {
                            items.push(
                                if paused {
                                    "Resume overlay"
                                } else {
                                    "Pause overlay"
                                }
                                .into(),
                            );
                        }
                        items.push("Exit tracker".into());
                        match menu(h, pt, &items) {
                            2 => {
                                let _ = launch("centre");
                            }
                            i if i == items.len() => break,
                            3 => toggle = true,
                            _ => {}
                        }
                        PostMessageW(h, WM_NULL, 0, 0);
                    }
                    _ => {}
                }
            } else if msg.message == restored {
                added = false;
            } else {
                DispatchMessageW(&msg);
            }
            if toggle {
                if failed {
                    failed = false;
                } else if !win.is_null()
                    && !stopping
                    && PostMessageW(win, PAUSE, usize::from(!paused), 0) != 0
                {
                    paused = !paused;
                }
            }
        }
        if let Some(c) = worker.as_ref() {
            let w = overlay(c);
            if !w.is_null() {
                PostMessageW(w, WM_CLOSE, 0, 0);
            }
        }
        Shell_NotifyIconW(NIM_DELETE, &icon);
        DestroyIcon(moon);
        DestroyIcon(pause);
        DestroyWindow(h);
    }
    Ok(())
}
