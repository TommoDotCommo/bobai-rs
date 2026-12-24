//! The sign-in process owns the tray icon. Only a running game needs the engine.
use super::*;
use std::process::{Child, Command};
use windows_sys::Win32::UI::Shell::{NIF_INFO, NIIF_INFO, NIM_MODIFY};
const CLASS: &str = "BobAI.Tray";
const EVENT: u32 = WM_APP + 42;
const CLICK: u32 = WM_APP + 44;
const RESTORE: u32 = WM_APP + 45;
static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

// Explorer can send notifications directly to the window procedure, bypassing
// GetMessage. Queue actionable events so the main loop owns all tray state.
unsafe extern "system" fn tray_proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == EVENT {
        if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
            PostMessageW(h, CLICK, w, l);
        }
        return 0;
    }
    if msg != 0 && TASKBAR.get() == Some(&msg) {
        PostMessageW(h, RESTORE, 0, 0);
        return 0;
    }
    proc(h, msg, w, l)
}

pub const PAUSE: u32 = WM_APP + 43;
/// Asks a tracker without a running game to stop.
const QUIT: u32 = WM_APP + 46;
pub const CENTRE: &str = "MechaBob  •  Control Centre";

pub fn singleton(name: &str) -> Result<bool> {
    unsafe {
        // Retain the kernel handle until process exit.
        let h = CreateMutexW(null(), 0, wide(name).as_ptr());
        ensure!(!h.is_null(), "Cannot create MechaBob session");
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return Ok(false);
        }
        Ok(true)
    }
}
pub fn focus_centre() -> bool {
    unsafe {
        let h = FindWindowW(null(), wide(CENTRE).as_ptr());
        if !h.is_null() {
            if IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
            return true;
        }
        false
    }
}
/// Give the Control Centre window the icons drawn for its title bar and taskbar
/// button. eframe would shrink one large picture for both.
pub fn dress_centre() {
    unsafe {
        let title = wide(CENTRE);
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, null(), title.as_ptr());
            if h.is_null() {
                return;
            }
            let mut id = 0;
            GetWindowThreadProcessId(h, &mut id);
            if id == GetCurrentProcessId() {
                break;
            }
        }
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let icon = app_icon(GetSystemMetrics(metric));
            SendMessageW(h, WM_SETICON, kind as usize, icon as isize);
        }
    }
}
unsafe fn open_centre(h: HWND) {
    SetForegroundWindow(h);
    if !focus_centre()
        && let Err(e) = launch("centre")
    {
        MessageBoxW(
            h,
            wide(&format!("Could not open Control Centre: {e}")).as_ptr(),
            wide("MechaBob").as_ptr(),
            MB_ICONERROR,
        );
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
/// Whether Hearthstone is open.
pub fn playing() -> bool {
    unsafe { !FindWindowW(null(), wide("Hearthstone").as_ptr()).is_null() }
}
/// How long an update waits for a tracker that is still saving a game.
const PATIENCE: Duration = Duration::from_secs(30);
/// Stop the tracker and wait until its program has ended.
pub fn stop() -> bool {
    let h = host();
    if h.is_null() {
        return true;
    }
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(h, &mut id);
        ended(id, PATIENCE, || {
            PostMessageW(h, QUIT, 0, 0);
        })
    }
}
/// Wait for a program to end. `ask` runs once it can be watched.
pub fn ended(id: u32, limit: Duration, ask: impl FnOnce()) -> bool {
    unsafe {
        let program = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
        // Otherwise it is there, but not ours to watch.
        let gone = program.is_null() && GetLastError() == ERROR_INVALID_PARAMETER;
        ask();
        if program.is_null() {
            return gone;
        }
        let done = WaitForSingleObject(program, limit.as_millis() as u32) == WAIT_OBJECT_0;
        CloseHandle(program);
        done
    }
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

pub fn run() -> Result<()> {
    if !singleton("Local\\BobAI.Tray")? {
        return Ok(());
    }
    unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            lpszClassName: class.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..std::mem::zeroed()
        };
        ensure!(RegisterClassW(&wc) != 0, "Cannot register MechaBob tray");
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
            "Cannot start MechaBob tray"
        );
        let mut icon: NOTIFYICONDATAW = std::mem::zeroed();
        icon.cbSize = std::mem::size_of_val(&icon) as u32;
        icon.hWnd = h;
        icon.uID = 1;
        icon.uCallbackMessage = EVENT;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        let small = GetSystemMetrics(SM_CXSMICON);
        let [active, asleep, pause] = [101, 102, 103].map(|id| self::icon(id, small));
        TASKBAR.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let game = wide("Hearthstone");
        let mut worker: Option<Child> = None;
        let mut paused = false;
        let mut previous = "";
        let mut added = false;
        let mut missing = 0;
        let mut stopping = false;
        let mut failed = false;
        let mut told = false;
        let mut leaving: Option<Instant> = None;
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
            // A game that is still being saved comes first. Whoever asked has given
            // up after a while, and then the tracker stays.
            if worker.is_none() && leaving.is_some_and(|t| t.elapsed() < PATIENCE) {
                break;
            }
            if playing && worker.is_none() && !failed {
                match Command::new(env::current_exe()?.with_file_name("mechabob-overlay.exe"))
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
                ("Sleeping", "Wakes when Hearthstone opens", asleep)
            } else if stopping || !playing {
                ("Finishing", "Saving game history", asleep)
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
                    "MechaBob · {label}\n{detail}\nClick for Control Centre"
                ));
                icon.szTip.fill(0);
                icon.szTip[..tip.len()].copy_from_slice(&tip);
                added = Shell_NotifyIconW(if added { NIM_MODIFY } else { NIM_ADD }, &icon) != 0;
                previous = label;
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            if msg.message == QUIT {
                leaving = Some(Instant::now());
            }
            let mut toggle = msg.message == PAUSE;
            if msg.message == CLICK {
                match msg.lParam as u32 {
                    WM_LBUTTONUP => {
                        open_centre(h);
                    }
                    WM_RBUTTONUP => {
                        let mut pt = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pt);
                        SetForegroundWindow(h);
                        let mut items =
                            vec![format!("{label} · {detail}"), "Open Control Centre".into()];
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
                                open_centre(h);
                            }
                            i if i == items.len() => break,
                            3 => toggle = true,
                            _ => {}
                        }
                        PostMessageW(h, WM_NULL, 0, 0);
                    }
                    _ => {}
                }
            } else if msg.message == RESTORE {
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
                    // The overlay just vanished. Say once how to bring it back.
                    if paused && !told {
                        told = true;
                        let mut note = icon;
                        note.uFlags = NIF_INFO;
                        note.dwInfoFlags = NIIF_INFO;
                        for (field, text) in [
                            (&mut note.szInfoTitle[..], "MechaBob is hidden"),
                            (
                                &mut note.szInfo[..],
                                "Still recording. Press Ctrl+Shift+B in Hearthstone or use this icon to bring it back.",
                            ),
                        ] {
                            let text = wide(text);
                            field[..text.len()].copy_from_slice(&text);
                        }
                        Shell_NotifyIconW(NIM_MODIFY, &note);
                    }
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
        DestroyWindow(h);
    }
    Ok(())
}

#[test]
fn shell_clicks_reach_the_loop_even_when_sent_synchronously() {
    unsafe {
        let class = wide("BobAI.Tray.Test");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            lpszClassName: class.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..std::mem::zeroed()
        };
        assert_ne!(RegisterClassW(&wc), 0);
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
        assert!(!h.is_null());
        let mut msg: MSG = std::mem::zeroed();
        for button in [WM_LBUTTONUP, WM_RBUTTONUP] {
            SendMessageW(h, EVENT, 1, button as isize);
            assert_ne!(PeekMessageW(&mut msg, h, CLICK, CLICK, PM_REMOVE), 0);
            assert_eq!(msg.lParam as u32, button);
            assert_eq!(PeekMessageW(&mut msg, h, CLICK, CLICK, PM_REMOVE), 0);
        }
        DestroyWindow(h);
    }
}
