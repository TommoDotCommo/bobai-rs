//! A window that stands in for Hearthstone while a recorded game plays again.
//!
//! The overlay treats it like the game: it lies on top, reads a log that keeps
//! growing and uses the same shortcuts. The window follows what the game acted
//! out, not what the overlay makes of it, so the two can be compared.
use super::{pieces::*, *};
use mechabob::{
    ink::{self, Glyph},
    mood::Mood,
    rehearsal::{Game, Player, Screen},
    table::{BOARD, HAND, SHOP, Spot, Table},
};
use std::sync::atomic::{AtomicI32, AtomicU64};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};

pub(super) const TITLE: &str = "MechaBob  •  Rehearsal";
const CLASS: &str = "MechaBob.Rehearsal";
/// Height of the controls below the table, in units of the screen's scale.
const BAR: i32 = 62;
/// The cards of a shop are there this long after the fight ends.
const OPEN: f64 = 0.3;
/// The time of day in the recording, and the height of the controls in pixels.
static CLOCK: AtomicU64 = AtomicU64::new(0);
static FOOT: AtomicI32 = AtomicI32::new(0);

/// The time of day in the recording. Empty outside a rehearsal.
pub(super) fn clock() -> Option<f64> {
    let t = f64::from_bits(CLOCK.load(Ordering::Relaxed));
    (t > 0.).then_some(t)
}
/// Ends the rehearsal that is open now.
pub(super) unsafe fn close() {
    let window = FindWindowW(wide(CLASS).as_ptr(), null());
    if !window.is_null() {
        PostMessageW(window, WM_CLOSE, 0, 0);
    }
}
/// An open rehearsal.
pub struct Show {
    window: isize,
    pub log: PathBuf,
    thread: Option<thread::JoinHandle<()>>,
}
impl Show {
    pub unsafe fn open(game: Game, turn: i32, cat: Arc<Catalog>, root: &Path) -> Result<Self> {
        let folder = root.with_file_name("rehearsal");
        let log = folder.join("Power.log");
        let root = root.to_owned();
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || unsafe {
            // A turn that is not there means the whole game.
            let from = game.turn(turn).filter(|_| turn > 1);
            match Stage::new(game, cat, &root, &folder) {
                Ok(mut stage) => {
                    if let Some(at) = from
                        && let Err(e) = stage.go(at + OPEN)
                    {
                        eprintln!("Rehearsal cannot start there · {e:#}");
                    }
                    let _ = tx.send(Ok(stage.window as isize));
                    if let Err(e) = stage.run() {
                        eprintln!("Rehearsal stopped · {e:#}");
                    }
                    DestroyWindow(stage.window);
                }
                Err(e) => drop(tx.send(Err(e))),
            }
        });
        let window = rx.recv().context("The rehearsal did not start")??;
        Ok(Self {
            window,
            log,
            thread: Some(thread),
        })
    }
    pub fn window(&self) -> HWND {
        self.window as HWND
    }
    pub unsafe fn ended(&self) -> bool {
        IsWindow(self.window()) == 0
    }
    /// The table without the controls below it.
    pub unsafe fn bounds(&self) -> RECT {
        let mut r = super::bounds(self.window());
        r.bottom -= FOOT.load(Ordering::Relaxed);
        r
    }
}
impl Drop for Show {
    fn drop(&mut self) {
        unsafe {
            PostMessageW(self.window(), WM_CLOSE, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "system" fn stage_proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        // Everything is drawn at once. Clearing first would only flicker.
        WM_ERASEBKGND => 1,
        WM_GETMINMAXINFO => {
            let info = &mut *(l as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: 960, y: 600 };
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

/// What a control does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Play,
    Back,
    On,
    Speed(f64),
    Track,
    End,
}
impl Act {
    fn label(self, stage: &Stage) -> String {
        match self {
            Self::Play if stage.player.over() => "Start again".into(),
            Self::Play if stage.player.paused => "Go on (Space)".into(),
            Self::Play => "Pause (Space)".into(),
            Self::Back => "Previous shop (←)".into(),
            Self::On => "Next shop (→)".into(),
            Self::Speed(1.) => "As it was played".into(),
            Self::Speed(n) => format!("{n} times as fast"),
            Self::Track => {
                let at = stage.pull.unwrap_or(stage.pointed);
                format!("{} at {}", place(&stage.player.game, at), minutes(at))
            }
            Self::End => "Close the rehearsal".into(),
        }
    }
}
/// "Turn 5, fight" and so on.
fn place(game: &Game, at: f64) -> String {
    let m = game.mark(at);
    match (m.turn, m.fight) {
        (0, _) => "Choosing heroes".into(),
        (n, true) => format!("Turn {n}, fight"),
        (n, false) => format!("Turn {n}, shop"),
    }
}
fn minutes(t: f64) -> String {
    format!("{}:{:02}", t as i32 / 60, t as i32 % 60)
}

struct Stage {
    window: HWND,
    player: Player,
    screen: Screen,
    cat: Arc<Catalog>,
    images: Images,
    /// Width and height, and how much of that the control bar takes.
    size: (i32, i32, i32),
    /// The empty table at the current size.
    mat: Vec<u32>,
    table: Option<Surface>,
    bar: Option<Surface>,
    /// What the pictures show, to draw only what is new.
    shown: (u64, i64),
    told: String,
    hits: Vec<(RECT, Act)>,
    hover: Option<Act>,
    /// The moment under the pointer, and the one it drags the knob to.
    pointed: f64,
    pull: Option<f64>,
}
impl Stage {
    unsafe fn new(game: Game, cat: Arc<Catalog>, root: &Path, folder: &Path) -> Result<Self> {
        let mut class: WNDCLASSW = std::mem::zeroed();
        let name = wide(CLASS);
        class.lpfnWndProc = Some(stage_proc);
        class.lpszClassName = name.as_ptr();
        class.hInstance = GetModuleHandleW(null());
        class.hIcon = app_icon(GetSystemMetrics(SM_CXICON));
        class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        ensure!(RegisterClassW(&class) != 0, "Cannot register the rehearsal");
        let player = Player::new(game, folder)?;
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let (w, h) = (work.right - work.left, work.bottom - work.top);
        // A game window at 16:9 with room for the controls.
        let high = h * 92 / 100;
        let wide_ = (high * 16 / 9).min(w * 96 / 100);
        let middle = [work.left + (w - wide_) / 2, work.top + (h - high) / 2];
        // For pictures: a fixed place, and whoever works here is not disturbed.
        let fixed = env::var("BOBAI_PREVIEW_PLACE").ok().and_then(|p| {
            let place = p.split(',').map(|n| n.trim().parse().ok());
            place.collect::<Option<Vec<i32>>>()?.try_into().ok()
        });
        let quiet = fixed.is_some();
        let [x, y, w, h]: [i32; 4] = fixed.unwrap_or([middle[0], middle[1], wide_, high]);
        let window = CreateWindowExW(
            0,
            name.as_ptr(),
            wide(TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        ensure!(!window.is_null(), "Cannot open the rehearsal");
        // A white title bar above a dark table is all one would see.
        for (what, color) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1),
            (DWMWA_CAPTION_COLOR, 0x1c120a),
        ] {
            DwmSetWindowAttribute(window, what as u32, (&raw const color).cast(), 4);
        }
        pieces::load_font();
        let images = Images::new(root, &cat);
        let mut stage = Self {
            window,
            player,
            screen: Screen::default(),
            cat,
            images,
            size: (0, 0, 0),
            mat: vec![],
            table: None,
            bar: None,
            shown: (u64::MAX, 0),
            told: String::new(),
            hits: vec![],
            hover: None,
            pointed: 0.,
            pull: None,
        };
        stage.publish();
        stage.fit();
        ShowWindow(window, if quiet { SW_SHOWNOACTIVATE } else { SW_SHOW });
        if !quiet {
            SetForegroundWindow(window);
        }
        Ok(stage)
    }
    fn publish(&self) {
        // Midnight itself would look like no clock at all.
        let t = self.player.clock().max(0.001);
        CLOCK.store(t.to_bits(), Ordering::Relaxed);
    }
    unsafe fn scale(&self) -> f64 {
        GetDpiForWindow(self.window).max(96) as f64 / 96.
    }
    unsafe fn foot(&self) -> i32 {
        (BAR as f64 * self.scale()).round() as i32
    }
    /// Follow the size of the window.
    unsafe fn fit(&mut self) {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(self.window, &mut r);
        // Another screen can have another scale at the same size.
        let size = (r.right, r.bottom, self.foot());
        if IsIconic(self.window) != 0 || size == self.size || r.right <= 0 {
            return;
        }
        self.size = size;
        FOOT.store(self.foot(), Ordering::Relaxed);
        let (w, h) = (r.right as u32, (r.bottom - self.foot()).max(1) as u32);
        self.mat = mat(w, h);
        self.shown.0 = u64::MAX;
        self.told.clear();
    }
    unsafe fn run(&mut self) -> Result<()> {
        let mut last = Instant::now();
        let mut look = Instant::now();
        loop {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                match msg.message {
                    WM_QUIT => return Ok(()),
                    WM_PAINT => {
                        self.blit();
                        ValidateRect(self.window, null());
                        continue;
                    }
                    WM_KEYDOWN => self.key(msg.wParam as u16)?,
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                        let at = [msg.lParam as i16, (msg.lParam >> 16) as i16].map(i32::from);
                        if self.mouse(msg.message, at)? {
                            return Ok(());
                        }
                    }
                    _ => {}
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            self.fit();
            // Moving the window holds up this loop. The game waits meanwhile.
            let passed = last.elapsed().as_secs_f64().min(0.1);
            last = Instant::now();
            if IsIconic(self.window) == 0 {
                let (screen, cat) = (&mut self.screen, &self.cat);
                self.player
                    .tick(passed, &mut |line| screen.feed(line, cat))?;
                self.publish();
            }
            let fresh = !self.images.collect().is_empty();
            if fresh || look.elapsed() >= Duration::from_millis(30) {
                look = Instant::now();
                self.draw(fresh);
            }
            MsgWaitForMultipleObjects(0, null(), 0, 12, QS_ALLINPUT);
        }
    }
    unsafe fn go(&mut self, to: f64) -> Result<()> {
        let busy = SetCursor(LoadCursorW(null_mut(), IDC_WAIT));
        let (screen, cat) = (std::cell::RefCell::new(&mut self.screen), &self.cat);
        let result = self.player.seek(
            to,
            || **screen.borrow_mut() = Screen::default(),
            &mut |line| screen.borrow_mut().feed(line, cat),
        );
        SetCursor(busy);
        self.publish();
        self.shown.0 = u64::MAX;
        result
    }
    unsafe fn act(&mut self, act: Act) -> Result<bool> {
        let at = self.player.at();
        match act {
            Act::Play if self.player.over() => {
                self.go(0.)?;
                self.player.paused = false;
            }
            Act::Play => self.player.paused = !self.player.paused,
            Act::Back => self.go(self.player.game.shop(at, false) + OPEN)?,
            Act::On => self.go(self.player.game.shop(at, true) + OPEN)?,
            Act::Speed(n) => self.player.speed = n,
            Act::Track => {}
            Act::End => return Ok(true),
        }
        self.told.clear();
        Ok(false)
    }
    unsafe fn key(&mut self, key: u16) -> Result<()> {
        let speed = |n: u16| Player::SPEEDS.get(usize::from(n - b'1' as u16)).copied();
        let act = match key {
            VK_SPACE => Act::Play,
            VK_LEFT => Act::Back,
            VK_RIGHT => Act::On,
            k if (b'1' as u16..=b'4' as u16).contains(&k) => {
                let Some(n) = speed(k) else { return Ok(()) };
                Act::Speed(n)
            }
            _ => return Ok(()),
        };
        self.act(act).map(|_| ())
    }
    /// Returns true when the rehearsal should close.
    unsafe fn mouse(&mut self, msg: u32, [x, y]: [i32; 2]) -> Result<bool> {
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let track = self.hits.iter().find(|h| h.1 == Act::Track).map(|h| h.0);
        if let Some(r) = track {
            let part = (x - r.left) as f64 / (r.right - r.left).max(1) as f64;
            self.pointed = part.clamp(0., 1.) * self.player.game.length;
        }
        let hit = self.hits.iter().find(|(r, _)| inside(r)).map(|h| h.1);
        if hit != self.hover || hit == Some(Act::Track) {
            self.hover = hit;
            self.told.clear();
        }
        match msg {
            WM_LBUTTONDOWN if hit == Some(Act::Track) => {
                SetCapture(self.window);
                self.pull = Some(self.pointed);
            }
            WM_LBUTTONDOWN => {
                if let Some(act) = hit {
                    return self.act(act);
                }
            }
            WM_MOUSEMOVE if self.pull.is_some() => self.pull = Some(self.pointed),
            WM_LBUTTONUP => {
                if let Some(to) = self.pull.take() {
                    ReleaseCapture();
                    self.go(to)?;
                }
            }
            _ => {}
        }
        Ok(false)
    }

    /// Copy the finished pictures to the window.
    unsafe fn blit(&self) {
        let dc = GetDC(self.window);
        let high = self.size.1 - FOOT.load(Ordering::Relaxed);
        for (picture, top, h) in [
            (&self.table, 0, high),
            (&self.bar, high, self.size.1 - high),
        ] {
            if let Some(s) = picture {
                GdiFlush();
                let saved = SaveDC(s.dc);
                SetMapMode(s.dc, MM_TEXT);
                BitBlt(dc, 0, top, self.size.0, h, s.dc, 0, 0, SRCCOPY);
                RestoreDC(s.dc, saved);
            }
        }
        ReleaseDC(self.window, dc);
    }
    unsafe fn draw(&mut self, fresh: bool) {
        if self.size.0 == 0 {
            return;
        }
        let left = self.screen.left(self.player.clock());
        let left = left.filter(|t| (0. ..=99.).contains(t)).map(|t| t as i64);
        let count = if self.player.over() {
            -2
        } else {
            left.unwrap_or(-1)
        };
        let now = (self.screen.changes(), count);
        let mut news = false;
        if fresh || now != self.shown {
            self.shown = now;
            self.draw_table(left);
            news = true;
        }
        let at = self.pull.unwrap_or(self.player.at());
        let told = format!(
            "{} {} {:?} {} {} {}",
            minutes(at),
            place(&self.player.game, at),
            self.hover,
            self.player.paused,
            self.player.over(),
            self.player.speed
        );
        // The knob moves by less than a pixel in half a second.
        if told != self.told {
            self.told = told;
            self.draw_bar(at);
            news = true;
        }
        if news {
            self.blit();
        }
    }
    unsafe fn draw_table(&mut self, left: Option<i64>) {
        let (w, h) = (self.size.0, self.size.1 - self.foot());
        set_unit((h as f64 / 10.8).round() as i32);
        let k = unit();
        let s = Surface::canvas((w as f64 / k) as i32, (h as f64 / k) as i32, k);
        for (row, line) in s
            .pixels()
            .chunks_exact_mut(s.stride)
            .zip(self.mat.chunks_exact(w as usize))
        {
            let n = row.len().min(line.len());
            row[..n].copy_from_slice(&line[..n]);
        }
        let state = self.screen.state(&self.cat);
        if let Some(state) = &state {
            self.cards(&s, state, (w as f64, h as f64));
        }
        if self.player.over() {
            let mid = (w as f64 / k / 2.) as i32;
            s.title(
                mid - 300,
                500,
                600,
                40,
                IVORY,
                "The game is over",
                DT_CENTER,
            );
            let text = "Press play to start again, or pick a turn below.";
            s.line(
                mid - s.width_of(text, 19) / 2,
                532,
                600,
                19,
                HUD_SILVER,
                text,
            );
        }
        if let Some(t) = left {
            let rows = Settings::default().rows;
            let table = Table {
                w: w as f64,
                h: h as f64,
                rows: &rows,
            };
            let (x, y) = table.at(Spot::Clock);
            let (x, y) = ((x / k) as i32, (y / k) as i32);
            s.round(x - 34, y - 19, 68, 38, 12, 0x100a06);
            s.round(x - 32, y - 17, 64, 34, 10, 0x3c2a1c);
            let color = if t <= 20 { RED } else { IVORY };
            s.title(x - 32, y, 64, 24, color, &t.to_string(), DT_CENTER);
        }
        self.table = Some(s);
    }
    /// Lays every card where the game would.
    unsafe fn cards(&mut self, s: &Surface, state: &State, (w, h): (f64, f64)) {
        let k = unit();
        let rows = Settings::default().rows;
        let table = Table { w, h, rows: &rows };
        let at = |spot| {
            let (x, y) = table.at(spot);
            ((x / k) as f32, (y / k) as f32)
        };
        let mid = (w / k / 2.) as f32;
        let images = &mut self.images;
        let hero = state.hero_card_id.clone().unwrap_or_default();
        let fight = state.phase == "combat";
        // The other side of the table: Bob with his buttons, or the opponent.
        let bob = at(Spot::Bob);
        if fight {
            if let Some(rival) = self.screen.rival(state, &self.cat) {
                s.medal(images, &rival.card_id, bob, 62., Metal::Iron, None);
            }
        } else if state.turn > 0 {
            s.face(Mood::Ready, bob, 66.);
            for (spot, sign, cost) in [
                (Spot::Upgrade, UPGRADE, state.tavern_upgrade_cost),
                (Spot::Refresh, REFRESH, state.refresh_cost),
                (Spot::Freeze, (Glyph::Snow, 0x346ca8), None),
            ] {
                let c = at(spot);
                s.knob(c, 40., sign, None);
                if let Some(n) = cost {
                    s.piece(Piece::Gold, c.0, c.1 + 42., 15., &n.to_string());
                }
            }
        }
        if state.turn > 0 {
            let c = (mid, 826.);
            s.medal(images, &hero, c, 62., Metal::Gold, None);
            s.piece(
                Piece::Tier,
                c.0 - 58.,
                c.1 - 56.,
                19.,
                &state.tavern_tier.to_string(),
            );
            s.life(c.0 + 50., c.1 + 56., 21., state.hp());
            if let Some(p) = &state.hero_power {
                let c = at(Spot::Power);
                if !s.medal(images, &p.card_id, c, 44., Metal::Gold, None) {
                    s.knob(c, 44., (Glyph::Bolt, 0x965222), None);
                }
            }
            if !fight {
                s.piece(Piece::Gold, mid + 400., 982., 30., &state.gold.to_string());
            }
        }
        // An attacking minion leans toward its target.
        let find = |id: i32| {
            [(SHOP, &state.opponent_board), (BOARD, &state.board)]
                .into_iter()
                .find_map(|(zone, cards)| {
                    let slot = cards.iter().position(|c| c.entity_id == id)? as i32 + 1;
                    let count = cards.len();
                    Some(at(Spot::Card { zone, slot, count }))
                })
        };
        let lunge = self.screen.attack.filter(|_| fight).and_then(|(a, b)| {
            let (from, to) = (find(a)?, find(b?)?);
            Some((a, ((to.0 - from.0) * 0.45, (to.1 - from.1) * 0.45)))
        });
        let top = if fight {
            &state.opponent_board
        } else {
            &state.shop
        };
        for (zone, cards) in [(SHOP, top), (BOARD, &state.board)] {
            let count = cards.len();
            let mut order: Vec<_> = (1..).zip(cards).collect();
            // Whoever attacks lies above the others.
            order.sort_by_key(|(_, c)| lunge.is_some_and(|(id, _)| id == c.entity_id));
            for (slot, c) in order {
                let mut p = at(Spot::Card { zone, slot, count });
                if let Some((_, by)) = lunge.filter(|(id, _)| *id == c.entity_id) {
                    p = (p.0 + by.0, p.1 + by.1);
                }
                token(s, images, c, p);
            }
        }
        if !fight || state.hand.len() <= 10 {
            let count = state.hand.len();
            for (slot, c) in (1..).zip(&state.hand) {
                let p = at(Spot::Card {
                    zone: HAND,
                    slot,
                    count,
                });
                if !printed(s, images, &c.card_id, (p.0, p.1 + 34.), 150) {
                    token(s, images, c, p);
                }
            }
        }
        if !state.choices.is_empty() {
            veil(s);
            let heroes = state.choices.iter().any(|c| c.card_type == "HERO");
            let count = state.choices.len();
            for (slot, c) in (1..).zip(&state.choices) {
                let zone = if heroes { 4 } else { 3 };
                let p = at(Spot::Card { zone, slot, count });
                if heroes {
                    let c = (p.0, p.1 + 120.);
                    if s.medal(
                        images,
                        &state.choices[slot as usize - 1].card_id,
                        c,
                        92.,
                        Metal::Gold,
                        None,
                    ) {
                        continue;
                    }
                }
                if !printed(s, images, &c.card_id, (p.0, p.1 + 170.), 236) {
                    token(s, images, c, (p.0, p.1 + 120.));
                }
            }
        }
    }
    unsafe fn draw_bar(&mut self, at: f64) {
        let k = self.scale();
        set_unit((k * 100.).round() as i32);
        let k = unit();
        let w = (self.size.0 as f64 / k) as i32;
        let s = Surface::canvas(w, BAR, k);
        s.fade(0, BAR, 0x26384c, 0x121c2a);
        s.fill(0, 0, w, 2, 0x4a90c8);
        s.fill(0, 2, w, 1, 0x0c121c);
        let mid = 33.;
        let mut hits = vec![];
        let mut hit = |x: i32, w: i32, act| {
            let r = [x, 6, x + w, BAR];
            let [left, top, right, bottom] = r.map(px);
            let top = top + self.size.1 - self.foot();
            hits.push((
                RECT {
                    left,
                    top,
                    right,
                    bottom: bottom + self.size.1 - self.foot(),
                },
                act,
            ));
        };
        let lit = |act| self.hover == Some(act);
        let paused = self.player.paused || self.player.over();
        for (x, r, act) in [
            (34., 15., Act::Back),
            (78., 21., Act::Play),
            (122., 15., Act::On),
        ] {
            let fill = if lit(act) { 0x8a5a1c } else { 0x5c3d1c };
            s.soft((x, mid), (r + 3., r + 3.), |ink, c, k| {
                let r = r * k;
                ink.disc(c, r + 1.2 * k, ink::NIGHT, 1.);
                ink.disc(c, r, fill, 1.);
                ink.disc((c.0, c.1 - r * 0.32), r * 0.62, 0xffffff, 0.09);
                sign(ink, act, paused, c, r);
                ink.band(c, (r, r), (r * 0.14).max(1.6 * k), Metal::Gold.shades());
            });
            hit(x as i32 - 22, 44, act);
        }
        // Where we are, or what the control under the pointer does.
        let game = &self.player.game;
        let say = match self.hover {
            Some(act) => act.label(self),
            _ => format!("{} of {}", minutes(at), minutes(game.length)),
        };
        s.title(158, 24, 180, 20, IVORY, &place(game, at), DT_LEFT);
        s.line(158, 36, 180, 14, DIM, &say);
        // Speeds and the way out.
        let end = w - 82;
        let first = end - 14 - 4 * 42;
        for (i, n) in Player::SPEEDS.into_iter().enumerate() {
            let x = first + 42 * i as i32;
            let act = Act::Speed(n);
            let on = self.player.speed == n;
            let ground = match (on, lit(act)) {
                (true, _) => 0x1c4c78,
                (_, true) => 0x2c4058,
                _ => 0x1a2838,
            };
            s.round(x, 20, 38, 27, 6, if on { GOLD } else { 0x3c5470 });
            s.round(x + 1, 21, 36, 25, 5, ground);
            s.title(
                x,
                34,
                38,
                17,
                if on { IVORY } else { DIM },
                &format!("{n}×"),
                DT_CENTER,
            );
            hit(x, 40, act);
        }
        let ground = if lit(Act::End) { 0x2c4058 } else { 0x1a2838 };
        s.round(end, 20, 66, 27, 6, 0x3c5470);
        s.round(end + 1, 21, 64, 25, 5, ground);
        s.title(end, 34, 66, 17, IVORY, "Close", DT_CENTER);
        hit(end, 66, Act::End);
        // The whole game as a rail: shops in brass, fights in iron.
        let (x, wide) = (352, first - 24 - 352);
        if wide > 80 {
            let spot = |t: f64| x as f64 + wide as f64 * (t / game.length.max(1.)).clamp(0., 1.);
            s.round(x - 2, 29, wide + 4, 12, 6, 0x080c12);
            let ends = game.marks.iter().skip(1).map(|m| m.at).chain([game.length]);
            for (m, end) in game.marks.iter().zip(ends) {
                let (a, b) = (spot(m.at), spot(end));
                let color = match (m.turn, m.fight) {
                    (0, _) => 0x3a3028,
                    (_, true) => 0x5a4a3c,
                    _ if end <= at => 0x4a94d0,
                    _ => 0x2c5a80,
                };
                s.fill(a as i32, 31, (b as i32 - a as i32 - 1).max(1), 8, color);
                if !m.fight && m.turn > 0 && b - a >= 14. {
                    let on = game.mark(at).turn == m.turn;
                    let tone = if on { IVORY } else { 0x98a4b4 };
                    let mid = (a + b) as i32 / 2;
                    s.title(mid - 16, 17, 32, 14, tone, &m.turn.to_string(), DT_CENTER);
                }
            }
            s.soft((spot(at) as f32, 35.), (11., 11.), |ink, c, k| {
                ink.disc(c, 9. * k, ink::NIGHT, 1.);
                ink.disc(c, 7.6 * k, 0xffd27a, 1.);
                ink.band(c, (8. * k, 8. * k), 2. * k, Metal::Gold.shades());
            });
            hit(x, wide, Act::Track);
        }
        self.hits = hits;
        self.bar = Some(s);
    }
}
/// The signs of a music player, in the brass of everything else here.
fn sign(ink: &mut ink::Ink, act: Act, paused: bool, c: (f32, f32), r: f32) {
    const TONE: u32 = 0xf9ecd6;
    let arrow = |ink: &mut ink::Ink, x: f32, dir: f32, size: f32| {
        let tip = (x + dir * size * 0.62, c.1);
        let back = x - dir * size * 0.42;
        ink.solid(
            &[(back, c.1 - size * 0.6), tip, (back, c.1 + size * 0.6)],
            TONE,
        );
    };
    match act {
        Act::Play if paused => arrow(ink, c.0, 1., r * 0.86),
        Act::Play => {
            for dx in [-0.42, 0.14] {
                let area = [c.0 + dx * r, c.1 - 0.44 * r, 0.28 * r, 0.88 * r];
                ink.plate(area, 0.06 * r, TONE, 1.);
            }
        }
        _ => {
            let dir = if act == Act::On { 1. } else { -1. };
            arrow(ink, c.0 - dir * 0.1 * r, dir, r * 0.72);
            let x = c.0 + dir * 0.46 * r - 0.08 * r;
            ink.plate([x, c.1 - 0.42 * r, 0.16 * r, 0.84 * r], 0.04 * r, TONE, 1.);
        }
    }
}
/// A minion or spell as it lies on the table.
unsafe fn token(s: &Surface, images: &mut Images, c: &Card, (x, y): (f32, f32)) {
    const R: f32 = 56.;
    s.medal(images, &c.card_id, (x, y), R, Metal::of(c.golden), None);
    let low = y + R * 1.06;
    if c.minion() {
        s.piece(Piece::Attack, x - 34., low, 17., &brief(c.attack));
        s.piece(Piece::Health, x + 34., low, 17., &brief(c.health));
    } else if c.cost > 0 && c.cost < 20 {
        s.piece(Piece::Gold, x, low, 15., &c.cost.to_string());
    }
}
/// A whole printed card. Returns false while there is no picture of it.
unsafe fn printed(
    s: &Surface,
    images: &mut Images,
    id: &str,
    (x, y): (f32, f32),
    wide: i32,
) -> bool {
    let Some(card) = images.read_on(id, wide, wide * 388 / 256, CLEAR) else {
        return false;
    };
    let (w, h) = (card.width() as i32, card.height() as i32);
    let k = unit() as f32;
    let (left, top) = ((x * k) as i32 - w / 2, (y * k) as i32 - h / 2);
    let pixels = s.pixels();
    for (j, row) in card.as_raw().chunks_exact(w as usize * 4).enumerate() {
        let line = top + j as i32;
        if !(0..s.rows as i32).contains(&line) {
            continue;
        }
        for (i, p) in row.as_chunks::<4>().0.iter().enumerate() {
            let column = left + i as i32;
            if (0..s.stride as i32).contains(&column) {
                let old = &mut pixels[line as usize * s.stride + column as usize];
                *old = mix(*old, [p[0], p[1], p[2]], p[3]);
            }
        }
    }
    true
}
fn mix(old: u32, new: [u8; 3], alpha: u8) -> u32 {
    let (old, a) = (old.to_le_bytes(), u32::from(alpha));
    u32::from_le_bytes(std::array::from_fn(|i| match new.get(i) {
        Some(n) => ((u32::from(old[i]) * (255 - a) + u32::from(*n) * a) / 255) as u8,
        None => 0,
    }))
}
/// Dims the table behind an offer.
unsafe fn veil(s: &Surface) {
    for p in s.pixels() {
        *p = mix(*p, [20, 10, 6], 150);
    }
}
/// The painted table, wide enough for any window.
fn mat(w: u32, h: u32) -> Vec<u32> {
    static ART: &[u8] = include_bytes!("../assets/mat.jpg");
    let art = image::load_from_memory(ART).expect("embedded artwork");
    let wide = (h as f64 * art.width() as f64 / art.height() as f64).round() as u32;
    let art = art
        .resize_exact(wide.max(1), h, FilterType::Triangle)
        .into_rgb8();
    let mut out = vec![0; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            // The floor goes on to both sides of the picture.
            let from = i64::from(x) - (i64::from(w) - i64::from(wide)) / 2;
            let inside = from.clamp(0, i64::from(wide) - 1);
            let [r, g, b] = art.get_pixel(inside as u32, y).0;
            out[(y * w + x) as usize] = u32::from_le_bytes([b, g, r, 0]);
        }
    }
    out
}
