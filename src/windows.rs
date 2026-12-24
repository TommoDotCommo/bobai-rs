//! Native Win32 overlay. Only the two narrow control strips receive clicks.
//! GDI objects live on this thread. No hooks, input injection or game memory.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
#[path = "centre.rs"]
pub mod centre;
#[path = "tray.rs"]
pub mod tray;
pub fn launch(mode: &str) -> std::io::Result<()> {
    launch_with(&[mode.as_ref()])
}
fn launch_with(args: &[&std::ffi::OsStr]) -> std::io::Result<()> {
    std::process::Command::new(env::current_exe()?.with_file_name("mechabob-overlay.exe"))
        .args(args)
        .spawn()
        .map(|_| ())
}
use image::{RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
// Shared handles belong to Windows. Request the nearest embedded size for each surface.
unsafe fn app_icon(size: i32) -> HICON {
    icon(101, size)
}
/// The numbers stand in mechabob.rc.
unsafe fn icon(id: usize, size: i32) -> HICON {
    LoadImageW(
        GetModuleHandleW(null()),
        id as *const u16,
        IMAGE_ICON,
        size,
        size,
        LR_SHARED,
    )
}
/// Grenze, the typeface of every title.
static TITLE_FONT: &[u8] = include_bytes!("../assets/fonts/title.ttf");
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const TRACKER_WIDTH: i32 = 352;
const TAB_WIDTH: i32 = 51;
#[path = "browser.rs"]
mod browser;
#[path = "guides.rs"]
mod guides;
#[path = "hud.rs"]
mod hud;
#[path = "marker.rs"]
mod marker;
#[path = "meta.rs"]
mod meta;
#[path = "pieces.rs"]
mod pieces;
#[path = "runs.rs"]
mod runs;
#[path = "scout.rs"]
mod scout;
#[path = "stage.rs"]
mod stage;
#[path = "stand_in.rs"]
mod stand_in;
use hud::*;
use mechabob::{flags::Flag, second::Second};
// Colours are 0xBBGGRR and match the Control Centre.
/// Keep a picture's own transparency instead of blending it.
const CLEAR: u32 = u32::MAX;
const BG: u32 = 0x21130d;
/// Titles, in the colour of candlelight.
const IVORY: u32 = 0xd6ecf9;
const LIGHT: u32 = 0xf6f0ed;
const DIM: u32 = 0xccb8ac;
const GOLD: u32 = 0x5cc2f6;
/// Good results only: a win, a board ahead of the average.
const MINT: u32 = 0xbce270;
/// The light behind MechaBob's lenses. Whatever has this colour, he says.
const SPARK: u32 = 0xffcd66;
const RED: u32 = 0x8c89ff;
const EDGE: u32 = 0x654939;
/// Width of the advisor panel in design units.
const ADVISOR_WIDTH: i32 = 378;
/// Leaves room for the resource strip above it and the countdown below it.
const ADVISOR_TOP: i32 = 84;
/// Between the name of the tavern and the list of players.
const TRACKER_TOP: i32 = 98;
// Panels are designed for a 1080p game. One design unit covers this many pixels.
// Every drawing thread has its own size to draw at.
thread_local! {
    static UNIT: std::cell::Cell<i32> = const { std::cell::Cell::new(100) };
}
static OPACITY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(248);
fn unit() -> f64 {
    f64::from(UNIT.get()) / 100.
}
fn set_unit(percent: i32) {
    UNIT.set(percent.max(1));
}
/// Follow the game's height, then apply the player's own size preference.
fn unit_for(height: i32, size: i32) -> i32 {
    let fit = (height as f64 / 10.8).clamp(85., 250.);
    (fit * size.clamp(60, 160) as f64 / 100.).round() as i32
}
fn px(v: i32) -> i32 {
    (v as f64 * unit()).round() as i32
}
fn design(v: i32) -> i32 {
    (v as f64 / unit()).round() as i32
}
/// Screen pixels to design units.
fn design_rect(r: &RECT) -> RECT {
    RECT {
        left: design(r.left),
        top: design(r.top),
        right: design(r.right),
        bottom: design(r.bottom),
    }
}
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    /// Top-down 32-bit pixels and their stride. Shapes and artwork write here.
    bits: *mut u32,
    stride: usize,
    rows: usize,
    /// Markers carry their own alpha. Panels get theirs when shown.
    marker: bool,
    old: HGDIOBJ,
    /// Design units.
    width: i32,
    art_bounds: std::cell::RefCell<Vec<(RECT, u32)>>,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
/// GDI colour to the bitmap's byte order.
fn rgb(c: u32) -> u32 {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
}
/// How much of a pixel lies inside a rounded rectangle.
fn cover(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let dx = (r - x).max(x - (w - r)).max(0.);
    let dy = (r - y).max(y - (h - r)).max(0.);
    if dx == 0. || dy == 0. {
        return 1.;
    }
    (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.)
}
impl Surface {
    unsafe fn canvas(w: i32, h: i32, zoom: f64) -> Self {
        let mut info: BITMAPINFO = std::mem::zeroed();
        let header = &mut info.bmiHeader;
        header.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.biWidth = (w as f64 * zoom).ceil() as i32 + 2;
        header.biHeight = -((h as f64 * zoom).ceil() as i32 + 2);
        header.biPlanes = 1;
        header.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bmp.is_null() && !bits.is_null());
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, TRANSPARENT as i32);
        // Text and lines are drawn at the final size, so they stay sharp.
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 1000, 1000, null_mut());
        let ext = (zoom * 1000.).round() as i32;
        SetViewportExtEx(dc, ext, ext, null_mut());
        Self {
            dc,
            bmp,
            bits: bits.cast(),
            stride: info.bmiHeader.biWidth as usize,
            rows: -info.bmiHeader.biHeight as usize,
            marker: false,
            old,
            width: w,
            art_bounds: Default::default(),
        }
    }
    unsafe fn new(w: i32, h: i32) -> Self {
        let s = Self::canvas(w, h, unit());
        s.pixels().fill(rgb(BG));
        s
    }
    #[allow(clippy::mut_from_ref)]
    unsafe fn pixels(&self) -> &mut [u32] {
        GdiFlush();
        std::slice::from_raw_parts_mut(self.bits, self.stride * self.rows)
    }
    unsafe fn fill(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let brush = CreateSolidBrush(color);
        FillRect(
            self.dc,
            &RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            brush,
        );
        DeleteObject(brush);
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn text(
        &self,
        x: i32,
        y: i32,
        width: i32,
        size: i32,
        color: u32,
        bold: bool,
        text: &str,
    ) -> i32 {
        self.draw_text(x, y, width, size, color, bold, text, DT_WORDBREAK)
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_text(
        &self,
        x: i32,
        y: i32,
        width: i32,
        size: i32,
        color: u32,
        bold: bool,
        text: &str,
        style: u32,
    ) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let f = CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            wide(if bold {
                "Segoe UI Semibold"
            } else {
                "Segoe UI"
            })
            .as_ptr(),
        );
        let old = SelectObject(self.dc, f);
        let mut r = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + 1000,
        };
        SetTextColor(self.dc, color);
        let s = wide(text);
        // Fractional scales can round a measured box below the last descender.
        let flags = style | DT_NOPREFIX | DT_NOCLIP;
        DrawTextW(self.dc, s.as_ptr(), -1, &mut r, flags | DT_CALCRECT);
        if style & DT_CALCRECT != 0 {
            SelectObject(self.dc, old);
            DeleteObject(f);
            return r.right - x;
        }
        r.right = x + width;
        DrawTextW(self.dc, s.as_ptr(), -1, &mut r, flags);
        SelectObject(self.dc, old);
        DeleteObject(f);
        r.bottom - y
    }
    unsafe fn art(
        &self,
        images: &mut Images,
        key: &str,
        x: i32,
        y: i32,
        size: i32,
        height: i32,
    ) -> bool {
        let bg = GetPixel(self.dc, x + size / 2, y + height / 2);
        let Some(im) = images.read_on(key, size, height, bg) else {
            return false;
        };
        let k = unit();
        let (w, h) = (im.width() as usize, im.height() as usize);
        self.art_bounds.borrow_mut().push((
            RECT {
                left: x,
                top: y,
                right: x + size,
                bottom: y + (h as f64 / k).ceil() as i32,
            },
            bg,
        ));
        let left = px(x) + (px(size) - w as i32) / 2;
        let top = px(y);
        let source = im.as_raw().as_chunks::<4>().0;
        let pixels = self.pixels();
        for (j, row) in source.chunks_exact(w).enumerate() {
            let line = top + j as i32;
            if line < 0 || line as usize >= self.rows {
                continue;
            }
            for (i, p) in row.iter().enumerate() {
                let column = left + i as i32;
                if (0..self.stride as i32).contains(&column) {
                    pixels[line as usize * self.stride + column as usize] = u32::from_le_bytes(*p);
                }
            }
        }
        true
    }
}
struct Images {
    folder: PathBuf,
    files: HashMap<String, (String, String)>,
    /// Hero powers have a round painting in another place.
    powers: std::collections::HashSet<String>,
    cache: HashMap<(String, i32, i32, u32), Option<RgbaImage>>,
    /// The painted part of cards and heroes, for portraits.
    faces: HashMap<String, RgbaImage>,
    queue: mpsc::SyncSender<String>,
    ready: mpsc::Receiver<(String, bool)>,
    pending: std::collections::HashSet<String>,
    retry: HashMap<String, Instant>,
}
impl Images {
    fn new(root: &Path, cat: &Catalog) -> Self {
        use std::hash::{Hash, Hasher};
        let folder = root.join("full-cards");
        let _ = fs::create_dir_all(&folder);
        let mut files = HashMap::new();
        let mut powers = std::collections::HashSet::new();
        // Never use arbitrary log text in a URL or file path. Invalidate old
        // renders when the card definition changes, even within a patch.
        for d in cat.cards.values() {
            let id = &d.card_id;
            if id.is_empty()
                || id.len() > 110
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                continue;
            }
            // Heroes have a painting but no card. It covers every skin too.
            let hero = d.card_type == "HERO";
            let suffix = if d.normal_db.is_some() { "_triple" } else { "" };
            let public = if hero {
                format!("256x/{id}.jpg")
            } else {
                format!("{id}{suffix}.png")
            };
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (
                &public, &d.name, d.tier, d.attack, d.health, d.cost, &d.text, &d.tribes,
            )
                .hash(&mut h);
            let kind = if hero { "jpg" } else { "png" };
            let local = format!("{id}-{:016x}.{kind}", h.finish());
            files.insert(id.clone(), (public, local));
            if d.card_type == "HERO_POWER" {
                powers.insert(id.clone());
            }
        }
        let (queue, jobs) = mpsc::sync_channel::<String>(128);
        let (done, ready) = mpsc::channel();
        let jobs = Arc::new(std::sync::Mutex::new(jobs));
        let shared = Arc::new(files.clone());
        for n in 0..3 {
            let jobs = jobs.clone();
            let files = shared.clone();
            let dir = folder.clone();
            let done = done.clone();
            thread::spawn(move || {
                let http = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(10))
                    .build();
                loop {
                    let job = jobs.lock().unwrap().recv();
                    let Ok(id) = job else { break };
                    let (name, local) = &files[&id];
                    let path = dir.join(local);
                    let result = (|| -> Result<()> {
                        use std::io::Read;
                        if path.exists() {
                            return Ok(());
                        }
                        let hero = name.ends_with(".jpg");
                        let folder = if hero { "" } else { "bgs/latest/enUS/256x/" };
                        let url = format!("https://art.hearthstonejson.com/v1/{folder}{name}");
                        let mut buf = vec![];
                        http.get(&url)
                            .call()?
                            .into_reader()
                            .take(2000000)
                            .read_to_end(&mut buf)?;
                        let format = if hero {
                            image::ImageFormat::Jpeg
                        } else {
                            image::ImageFormat::Png
                        };
                        let im = image::load_from_memory_with_format(&buf, format)?;
                        ensure!(
                            im.width() >= 128 && (hero || im.height() > im.width()),
                            "Incomplete card"
                        );
                        let temp = path.with_extension(format!("{}-{n}.part", std::process::id()));
                        fs::write(&temp, &buf)?;
                        if let Err(e) = fs::rename(&temp, &path) {
                            let _ = fs::remove_file(&temp);
                            if !path.exists() {
                                return Err(e.into());
                            }
                        }
                        Ok(())
                    })();
                    if let Err(e) = &result
                        && env::var_os("BOBAI_CENTRE_TEST").is_some()
                    {
                        eprintln!("Card {name}: {e}");
                    }
                    if done.send((id, result.is_ok())).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            folder,
            files,
            powers,
            cache: HashMap::new(),
            faces: HashMap::new(),
            queue,
            ready,
            pending: Default::default(),
            retry: Default::default(),
        }
    }
    fn collect(&mut self) -> Vec<String> {
        let mut loaded = vec![];
        for (id, ok) in self.ready.try_iter() {
            self.pending.remove(&id);
            if ok {
                loaded.push(id);
            } else {
                self.retry
                    .insert(id, Instant::now() + Duration::from_secs(600));
            }
        }
        self.retry.retain(|id, time| {
            if Instant::now() >= *time {
                loaded.push(id.clone());
                false
            } else {
                true
            }
        });
        if !loaded.is_empty() {
            self.cache.retain(|(key, _, _, _), _| !loaded.contains(key));
        }
        loaded
    }
    /// Whether there is a picture to wait for.
    fn knows(&self, key: &str) -> bool {
        self.files.contains_key(key)
    }
    /// Kept apart from whole cards, which take ten times the memory.
    fn face(&mut self, key: &str) -> Option<&RgbaImage> {
        if !self.faces.contains_key(key) {
            let art = guides::crop(self, key)?;
            let size = (px(design(256)), px(design(388)));
            self.cache.remove(&(key.into(), size.0, size.1, CLEAR));
            if self.faces.len() > 400 {
                self.faces.clear();
            }
            self.faces.insert(key.into(), art);
        }
        self.faces.get(key)
    }
    fn read(&mut self, key: &str, size: i32, height: i32) -> Option<&RgbaImage> {
        self.read_on(key, size, height, BG)
    }
    fn read_on(&mut self, key: &str, size: i32, height: i32, bg: u32) -> Option<&RgbaImage> {
        let (_, file) = self.files.get(key)?;
        if self.cache.len() > 220 {
            self.cache.clear();
        }
        let (size, height) = (px(size).max(1), px(height).max(1));
        self.cache
            .entry((key.into(), size, height, bg))
            .or_insert_with(|| {
                let path = self.folder.join(file);
                if !path.exists() {
                    if !self.pending.contains(key) && !self.retry.contains_key(key) {
                        if self.queue.try_send(key.into()).is_ok() {
                            self.pending.insert(key.to_owned());
                        } else {
                            self.retry
                                .insert(key.to_owned(), Instant::now() + Duration::from_secs(3));
                        }
                    }
                    return None;
                }
                let im = image::open(path).ok()?;
                let mut buf = im
                    .resize(size as u32, height as u32, FilterType::Triangle)
                    .to_rgba8();
                for pix in buf.pixels_mut() {
                    let [r, g, b, a] = pix.0;
                    if bg == CLEAR {
                        pix.0 = [b, g, r, a];
                        continue;
                    }
                    let mix = |c: u8, bg: u8| {
                        ((c as u32 * a as u32 + bg as u32 * (255 - a as u32)) / 255) as u8
                    };
                    pix.0 = [
                        mix(b, (bg >> 16) as u8),
                        mix(g, (bg >> 8) as u8),
                        mix(r, bg as u8),
                        255,
                    ];
                }
                Some(buf)
            })
            .as_ref()
    }
}
/// The tray looks for the overlay by this name. A rehearsal has another one, so
/// that it never passes for the overlay of a real game.
fn class() -> &'static str {
    if stand_in::clock().is_some() {
        "MechaBobRehearsalUI"
    } else {
        "BobAiRustUI"
    }
}
struct Window(HWND, &'static str);
impl Window {
    unsafe fn new(title: &'static str, pass: bool) -> Self {
        let ex = WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | if pass { WS_EX_TRANSPARENT } else { 0 };
        let hwnd = CreateWindowExW(
            ex,
            wide(class()).as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!hwnd.is_null(), "CreateWindow failed: {}", GetLastError());
        Self(hwnd, title)
    }
    unsafe fn hide(&self) {
        ShowWindow(self.0, SW_HIDE);
        stage::remove(self.0);
    }
    /// Soft corners, a thin brass edge and a claw with a small lens in each
    /// corner. Headers join the panel below them.
    unsafe fn shape(&self, s: &Surface, w: usize, h: usize, design_h: i32) {
        let bottom = matches!(self.1, "Advice" | "Panel");
        let top = self.1 == "BobAI Rust" || self.1 == "BobAI Tracker" && design_h == TRACK_HEAD;
        let k = unit() as f32;
        // Claws keep out of the way on a strip that stands alone.
        let size = k * if top || bottom {
            15.
        } else {
            (design_h as f32 * 0.26).min(15.)
        };
        let r = 9. * k;
        let line = 1.2 * k.max(0.85);
        let pixels = s.pixels();
        // A joined side lies far outside, so it has neither corners nor an edge.
        let above = if bottom { 3. * r } else { 0. };
        let half = (
            w as f32 / 2.,
            (h as f32 + above + if top { 3. * r } else { 0. }) / 2.,
        );
        for y in 0..h {
            let dy = y as f32 + 0.5 + above - half.1;
            for (x, p) in pixels[y * s.stride..][..w].iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - half.0;
                let (qx, qy) = (dx.abs() - half.0 + r, dy.abs() - half.1 + r);
                let out = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r;
                let a = (0.5 - out).clamp(0., 1.);
                let (cx, cy) = (half.0 - dx.abs(), half.1 - dy.abs());
                // A claw holds each corner: straight outside, hollow inside.
                let claw = if cx.max(cy) < size {
                    let hollow = (cx - size).hypot(cy - size);
                    (hollow - size * 0.68 + 0.5).clamp(0., 1.)
                } else {
                    0.
                };
                let brass = (out + line + 0.5).clamp(0., 1.).max(claw);
                if brass > 0. {
                    // Lit from above, like everything on the table.
                    let up = if dy >= 0. {
                        0.
                    } else if claw > 0. {
                        1. - cy / size * 0.8
                    } else if qy > qx.max(0.) - r {
                        (qy / r).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let old = p.to_le_bytes();
                    let tone = |low: f32, high: f32| low + (high - low) * up;
                    let mut new = [tone(50., 104.), tone(100., 184.), tone(150., 240.)];
                    let gem = (cx - size * 0.4).hypot(cy - size * 0.4);
                    let (rim, lens) = (
                        (size * 0.2 - gem + 0.5).clamp(0., 1.),
                        (size * 0.135 - gem + 0.5).clamp(0., 1.),
                    );
                    for (v, (dark, lit)) in
                        new.iter_mut().zip([(14., 255.), (26., 216.), (44., 130.)])
                    {
                        *v += (dark - *v) * rim;
                        *v += (lit - *v) * lens;
                    }
                    *p = u32::from_le_bytes(std::array::from_fn(|i| match new.get(i) {
                        Some(new) => (old[i] as f32 * (1. - brass) + new * brass) as u8,
                        None => 0,
                    }));
                }
                *p = if a == 1. {
                    *p | 0xff000000
                } else {
                    let [b, g, r, _] = p.to_le_bytes();
                    let m = |v: u8| (v as f32 * a) as u8;
                    u32::from_le_bytes([m(b), m(g), m(r), (255. * a) as u8])
                };
            }
        }
    }
    /// Position and height are in design units.
    unsafe fn show(&self, s: &Surface, x: i32, y: i32, h: i32) {
        let pt = POINT { x: px(x), y: px(y) };
        // Rounding both edges keeps stacked windows free of gaps.
        let size = SIZE {
            cx: (px(x + s.width) - pt.x).clamp(1, s.stride as i32),
            cy: (px(y + h) - pt.y).clamp(1, s.rows as i32),
        };
        if !s.marker {
            self.shape(s, size.cx as usize, size.cy as usize, h);
        }
        self.blit(
            s,
            pt,
            size,
            OPACITY.load(std::sync::atomic::Ordering::Relaxed),
        );
        ShowWindow(self.0, SW_SHOWNOACTIVATE);
    }
    /// Put finished pixels on the screen, everything in screen pixels.
    unsafe fn blit(&self, s: &Surface, pt: POINT, size: SIZE, alpha: u8) {
        GdiFlush();
        SetMapMode(s.dc, MM_TEXT);
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let ok = UpdateLayeredWindow(
            self.0,
            null_mut(),
            &pt,
            &size,
            s.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        );
        if ok == 0 {
            eprintln!("Layered window error {}", GetLastError());
            return;
        }
        if let Some(folder) = env::var_os("BOBAI_PREVIEW_DIR") {
            let pixels = s.pixels();
            let picture = image::RgbaImage::from_fn(size.cx as u32, size.cy as u32, |x, y| {
                let [b, g, r, a] = pixels[y as usize * s.stride + x as usize].to_le_bytes();
                let straight = |v: u8| ((v as u16 * 255) / a.max(1) as u16).min(255) as u8;
                image::Rgba([straight(r), straight(g), straight(b), a])
            });
            picture
                .save(PathBuf::from(folder).join(format!("{}.png", self.1)))
                .expect("write preview");
            stage::put(self.0, pt, alpha, picture);
        }
    }
    /// Show a window above MechaBob's other windows without taking the focus.
    unsafe fn raise(&self) {
        SetWindowPos(
            self.0,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    advisor: [i32; 2],
    tracker: [i32; 2],
    focus: bool,
    keep_visible: bool,
    compact: bool,
    folded: bool,
    enabled: bool,
    counters: bool,
    /// The board beside the average one of the turn.
    pace: bool,
    /// Play the position forward and say so when another move looks stronger.
    second: bool,
    images: bool,
    previews: bool,
    show: bool,
    key_alerts: bool,
    extras: bool,
    metrics: bool,
    grades: bool,
    outlook: bool,
    threats: bool,
    picks: bool,
    rows: [[i32; 3]; 5],
    warp: [i32; 3],
    /// When the next move appears.
    assist: mechabob::moment::Assist,
    /// Draw moves on the table.
    guides: bool,
    /// Point at a card to ask about it.
    ask: bool,
    last_call: bool,
    /// Flash cards that should not be rolled away.
    flash: bool,
    sound: bool,
    /// Fades and pulses.
    motion: bool,
    hotkeys: bool,
    hide_solo: Option<bool>,
    /// Panel size on top of the automatic fit, in percent.
    size: i32,
    /// Panel opacity in percent.
    opacity: i32,
    /// Pixels per 100 design units when the positions were saved.
    unit: i32,
    /// The game window they belong to: left, top, right and bottom.
    game: [i32; 4],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            advisor: [-1, -1],
            tracker: [-1, -1],
            focus: true,
            keep_visible: true,
            compact: false,
            // Open, it covers the game's own list of players.
            folded: true,
            enabled: true,
            counters: true,
            pace: true,
            second: false,
            images: true,
            previews: true,
            show: true,
            key_alerts: true,
            extras: true,
            metrics: true,
            grades: true,
            outlook: true,
            threats: true,
            picks: true,
            rows: [
                [500, 367, 129],
                [500, 686, 129],
                [475, 895, 105],
                [500, 320, 282],
                [500, 302, 265],
            ],
            // Unmeasured default. Align it once from the right-click menu.
            warp: [500, 367, 150],
            assist: Default::default(),
            guides: true,
            ask: true,
            last_call: true,
            flash: true,
            sound: false,
            motion: true,
            hotkeys: true,
            hide_solo: None,
            size: 100,
            opacity: 95,
            unit: 100,
            game: [0; 4],
        }
    }
}
impl Settings {
    /// Set the drawing scale for a game window and keep saved panels beside the
    /// edge they were nearest to. Takes screen pixels.
    fn fit(&mut self, r: &RECT) {
        let next = unit_for(r.bottom - r.top, self.size);
        set_unit(next);
        OPACITY.store(
            (self.opacity.clamp(40, 100) * 255 / 100) as u8,
            std::sync::atomic::Ordering::Relaxed,
        );
        self.place(r, next);
    }
    /// Move saved panels for a new drawing scale without applying it.
    fn place(&mut self, r: &RECT, next: i32) {
        let px = |v: i32| (v as f64 * next as f64 / 100.).round() as i32;
        let height = r.bottom - r.top;
        // A game that is starting shows a tiny window first.
        if height < 200 {
            return;
        }
        let old = std::mem::replace(&mut self.unit, next).max(1);
        let now = [r.left, r.top, r.right, r.bottom];
        let before = std::mem::replace(&mut self.game, now);
        let moved = before != now && before != [0; 4];
        // The advisor used to start lower, where it hid the game's countdown.
        if self.advisor == [r.right - px(ADVISOR_WIDTH + 16), r.top + height / 6] {
            self.advisor = [-1, -1];
        }
        for (pos, w, left) in [
            (&mut self.advisor, ADVISOR_WIDTH, false),
            (&mut self.tracker, TRACKER_WIDTH, true),
        ] {
            let was = w * old / 100;
            if pos[1] == -1 {
                // Never moved: it goes to its usual place below.
            } else if moved {
                let scale = f64::from(next) / f64::from(old);
                *pos = mechabob::table::carry(*pos, [was, px(w)], before, now, scale);
                pos[1] = pos[1].min(r.bottom - px(70));
            } else if old != next && pos[0] + was / 2 > (r.left + r.right) / 2 {
                pos[0] += was - px(w);
            }
            if pos[1] == -1
                || pos[0] < r.left - 5
                || pos[0] + px(w) > r.right + 5
                || pos[1] < r.top
                || pos[1] > r.bottom - px(70)
            {
                *pos = [
                    if left {
                        r.left + px(16)
                    } else {
                        r.right - px(w + 16)
                    },
                    r.top + px(if left { TRACKER_TOP } else { ADVISOR_TOP }),
                ]
            }
        }
    }
    fn row(&self, zone: usize) -> [i32; 3] {
        self.rows.get(zone).copied().unwrap_or(self.warp)
    }
    fn row_mut(&mut self, zone: usize) -> &mut [i32; 3] {
        self.rows.get_mut(zone).unwrap_or(&mut self.warp)
    }
    fn load(path: &Path) -> Self {
        if let Some(mut s) = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
        {
            // Migrate only former defaults. Respect hand-aligned rows.
            let fresh = Self::default().rows;
            if matches!(s.rows[0], [500, 302, 140] | [500, 367, 127]) {
                s.rows[0] = fresh[0];
            }
            if s.rows[1] == [500, 686, 140] {
                s.rows[1] = fresh[1];
            }
            return s;
        }
        let mut v: Value = fs::read(path.with_file_name("overlay.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if let Some(o) = v["badges"].as_object().cloned() {
            for (k, val) in o {
                v[k] = val
            }
        }
        serde_json::from_value(v).unwrap_or_default()
    }
    fn save(&self, path: &Path) {
        if let Ok(v) = serde_json::to_vec(self) {
            let _ = fs::write(path, v);
        }
    }
}
unsafe fn bounds(game: HWND) -> RECT {
    let mut r: RECT = std::mem::zeroed();
    let mut o = POINT { x: 0, y: 0 };
    if !game.is_null() && GetClientRect(game, &mut r) != 0 && ClientToScreen(game, &mut o) != 0 {
        r.left = o.x;
        r.right += o.x;
        r.top = o.y;
        r.bottom += o.y;
    } else {
        r.right = GetSystemMetrics(SM_CXSCREEN);
        r.bottom = GetSystemMetrics(SM_CYSCREEN)
    }
    r
}
#[derive(Default)]
struct Scroll {
    offset: i32,
    limit: i32,
    key: String,
}
impl Scroll {
    unsafe fn display(
        &mut self,
        window: &Window,
        surface: &Surface,
        pos: [i32; 2],
        height: i32,
        available: i32,
        key: String,
    ) {
        if key != self.key {
            self.offset = 0;
            self.key = key;
        }
        let visible = height.min(available.max(1));
        self.limit = height - visible;
        self.offset = self.offset.clamp(0, self.limit);
        if self.limit == 0 {
            window.show(surface, pos[0], pos[1], height);
            return;
        }
        let w = surface.width;
        let crop = Surface::new(w, visible);
        let skip = px(self.offset) as usize * surface.stride;
        let source = &surface.pixels()[skip..];
        let target = crop.pixels();
        let n = source.len().min(target.len());
        target[..n].copy_from_slice(&source[..n]);
        // Hide clipped artwork while scrolling. The row still has its hover preview.
        for &(rect, color) in surface.art_bounds.borrow().iter() {
            let top = rect.top - self.offset;
            let bottom = rect.bottom - self.offset;
            if top < 0 || bottom > visible {
                crop.fill(rect.left, top, rect.right - rect.left, bottom - top, color);
            }
        }
        let thumb = (visible * visible / height).max(24);
        let track = visible - 16;
        crop.round(
            w - 6,
            8 + self.offset * (track - thumb).max(0) / self.limit,
            3,
            thumb,
            1,
            0x3a6896,
        );
        window.show(&crop, pos[0], pos[1], visible);
    }
}
/// What a marker may still say while the player thinks alone: facts, no advice.
fn hush(label: &str) -> &str {
    ["TRIPLE", "PAIR", "CORE", "SUPPORT"]
        .into_iter()
        .find(|fact| label.ends_with(fact))
        .unwrap_or("")
}
fn load_pin(root: &Path, cat: &Catalog) -> Option<String> {
    let name = fs::read_to_string(root.join("pinned-build.txt")).ok()?;
    cat.builds
        .iter()
        .find(|b| b.name == name)
        .map(|b| b.name.clone())
}
fn save_pin(root: &Path, name: Option<&str>) -> std::io::Result<()> {
    let tmp = root.join(format!("pinned-build-{}.tmp", std::process::id()));
    fs::write(&tmp, name.unwrap_or_default())?;
    fs::rename(tmp, root.join("pinned-build.txt"))
}

struct Ui {
    pin: Option<String>,
    last_shop: Option<Box<State>>,
    pin_guide: Option<Page>,
    pin_badges: Option<Vec<Badge>>,
    browser: browser::Browser,
    pinned: Window,
    guide: Option<Page>,
    last_page: [usize; 6],
    advice_scroll: Scroll,
    panel_scroll: Scroll,
    right: Window,
    left: Window,
    advisor: Window,
    tracker: Window,
    counter: Window,
    preview: Window,
    scout_panel: Window,
    scout_cards: Vec<(RECT, String)>,
    scout_area: Option<(RECT, usize)>,
    scout_key: String,
    badges: Vec<Window>,
    images: Images,
    tab: usize,
    index: usize,
    previous_tab: usize,
    settings: Settings,
    hits: Vec<(RECT, String)>,
    scout_hits: Vec<(RECT, usize)>,
    hover: String,
    since: Instant,
    align: Option<usize>,
    manual: Option<usize>,
    guides: guides::Guides,
    /// The next move may be shown now. Off while the player thinks alone.
    speaks: bool,
    /// A short word in the header after a shortcut.
    notice: Option<(String, Instant)>,
    flags: mechabob::flags::Book,
    /// The last move that was on screen, for a flag that comes a little late.
    last: Option<mechabob::flags::Flag>,
    /// Whether the advice on screen has a flag. Empty while there is none.
    flagged: Option<bool>,
    /// A recorded game plays again. Nothing about it goes into the records.
    rehearsal: bool,
}
impl Ui {
    unsafe fn new(settings: Settings, images: Images) -> Self {
        pieces::load_font();
        Self {
            browser: Default::default(),
            pin: None,
            last_shop: None,
            pin_guide: None,
            pin_badges: None,
            pinned: Window::new("Live build", true),
            guide: None,
            last_page: [0; 6],
            right: Window::new("BobAI Rust", false),
            left: Window::new("BobAI Tracker", false),
            advisor: Window::new("Advice", true),
            tracker: Window::new("Panel", true),
            counter: Window::new("Counters", true),
            preview: Window::new("Preview", true),
            scout_panel: Window::new("Last board", true),
            scout_cards: vec![],
            scout_area: None,
            scout_key: String::new(),
            badges: vec![],
            images,
            tab: 0,
            advice_scroll: Scroll::default(),
            panel_scroll: Scroll::default(),
            index: 0,
            previous_tab: 0,
            settings,
            hits: vec![],
            scout_hits: vec![],
            hover: String::new(),
            since: Instant::now(),
            align: None,
            manual: None,
            // Last, so that marks and answers lie above the panels.
            guides: guides::Guides::new(),
            speaks: true,
            notice: None,
            flags: Default::default(),
            last: None,
            flagged: None,
            rehearsal: false,
        }
    }
    /// What is changed in a rehearsal stays there.
    fn store(&self, path: &Path) {
        if !self.rehearsal {
            self.settings.save(path);
        }
    }
    /// Keeps the advice on screen for later, or lets go of it again.
    fn flag(&mut self, v: &View) {
        let shown = self.position(v).filter(|_| self.speaks);
        let late = shown.is_none();
        let text = match shown.or_else(|| self.last.clone()) {
            None => "Nothing to flag",
            Some(flag) => match self.flags.toggle(flag) {
                Ok(true) if late => "Last move flagged",
                Ok(true) => "Flagged",
                Ok(false) => "Flag removed",
                Err(e) => {
                    eprintln!("Flag not saved · {e}");
                    "Flag not saved"
                }
            },
        };
        self.notice = Some((text.into(), Instant::now()));
    }
    fn position(&self, v: &View) -> Option<Flag> {
        let flag = Flag::of(v, &guides::date())?;
        Some(Flag {
            rehearsal: self.rehearsal,
            ..flag
        })
    }
    fn look_for_flag(&mut self, v: &View) {
        let s = v.build_state.as_ref().or(v.visit.as_ref());
        self.flagged = s
            .filter(|_| self.speaks && !v.plan.is_empty())
            .map(|s| self.flags.at(s).is_some());
        // Ending the turn is rarely the move that went wrong.
        if self.flagged.is_some() && v.plan.iter().any(|a| a.kind != "END_TURN") {
            self.last = self.position(v);
        }
    }
    unsafe fn hide(&mut self) {
        self.guides.clear();
        for win in [
            &self.right,
            &self.left,
            &self.advisor,
            &self.tracker,
            &self.pinned,
            &self.counter,
            &self.preview,
            &self.scout_panel,
        ]
        .into_iter()
        .chain(&self.badges)
        {
            win.hide()
        }
    }
    /// Keep both panels on the game. Positions are saved in screen pixels.
    fn place(&mut self, r: &RECT) {
        self.settings.fit(r);
    }

    fn refresh_pin(&mut self, v: &View, cat: &Catalog) {
        if v.context.is_empty() {
            self.last_shop = None;
        } else if let Some(s) = v.build_state.as_ref().filter(|s| s.phase == "recruit") {
            self.last_shop = Some(s.clone());
        }
        let build = cat
            .builds
            .iter()
            .find(|b| Some(&b.name) == self.pin.as_ref());
        self.pin_guide = build.and_then(|b| {
            v.build_state
                .as_deref()
                .or(self.last_shop.as_deref())
                .map(|s| pinned_guide(s, cat, b))
        });
        let marked = v.build_state.as_ref().filter(|_| !v.bare);
        self.pin_badges = marked.map(|s| build_badges(s, cat, build, &v.badges));
        self.browser.key_offers.clear();
        if let Some(s) = &v.build_state {
            let offers = if s.phase == "pick" {
                &s.choices
            } else {
                &s.shop
            };
            for b in &cat.builds {
                if offers
                    .iter()
                    .any(|c| BuildRole::for_card(b, c) == Some(BuildRole::Key))
                {
                    self.browser.key_offers.insert(b.name.clone());
                }
            }
        }
        self.browser.pin = self.pin.clone();
    }
    /// Move to the next or previous tracker tab from the keyboard.
    fn cycle(&mut self, v: &View, forward: bool) {
        self.browser.open = false;
        self.settings.folded = false;
        self.last_page[self.tab] = self.index;
        self.tab = (self.tab + if forward { 1 } else { 5 }) % 6;
        self.index = self.last_page[self.tab].min(v.tabs[self.tab].len().saturating_sub(1));
    }
    fn toggle_pin(&mut self, v: &View, cat: &Catalog, root: &Path) -> Result<()> {
        let Some(build) = v.tabs[3]
            .get(self.index)
            .and_then(|page| build_on_page(cat, page))
        else {
            return Ok(());
        };
        let next = (self.pin.as_ref() != Some(&build.name)).then(|| build.name.clone());
        // A rehearsal leaves the build for the next real game alone.
        if !self.rehearsal {
            save_pin(root, next.as_deref())?;
        }
        self.pin = next;
        self.refresh_pin(v, cat);
        Ok(())
    }
    /// Takes the game window in screen pixels. Everything below uses design units.
    unsafe fn paint(&mut self, v: &View, screen: &RECT, game: bool) {
        self.hits.clear();
        self.scout_hits.clear();
        self.place(screen);
        self.look_for_flag(v);
        if v.context.is_empty() {
            self.guide = None;
        } else if let Some(guide) = v.tabs[3].iter().find(|p| p.title == "Build guide") {
            self.guide = Some(guide.clone());
        }
        let r = &design_rect(screen);
        let s = &self.settings;
        let [x, y] = s.advisor.map(design);
        let head = Surface::new(ADVISOR_WIDTH, HEAD);
        let quiet = !self.speaks && (v.picking || !v.plan.is_empty());
        let notice = self.notice.as_ref().map(|(text, _)| text.as_str());
        head.advisor_header(v, s, self.align.is_some(), quiet, notice, self.flagged);
        self.right.show(&head, x, y, HEAD);
        // Attach resources to the draggable advisor, moving below the header
        // only when the saved position leaves no room above it.
        let mut y = y;
        let counters = s.counters && !v.counters.is_empty();
        if counters {
            let h = STRIP;
            let bar = Surface::new(ADVISOR_WIDTH, h);
            bar.lamp(h);
            bar.strip(&v.counters);
            let top = if y - r.top >= h + 6 {
                y - h - 6
            } else {
                let top = y + HEAD;
                y += h;
                top
            };
            self.counter.show(&bar, x, top, h);
        } else {
            self.counter.hide();
        }
        let a = Surface::new(378, 2400);
        let mut py = 6;
        if !s.compact && !counters {
            let mode = v
                .context
                .replacen("duos", "Duos", 1)
                .replacen("solo", "Solo", 1);
            py += a.text(16, py, 346, 14, DIM, true, &mode) + 7;
        }
        for fight in &v.prior_fights {
            py = a.fight_summary(py, fight);
        }
        if !v.in_combat {
            for text in &v.reminders {
                py = a.reminder(py, text);
            }
        }
        let top = py;
        let mut steps = vec![];
        let story = v.story.as_ref().filter(|_| v.context.is_empty());
        let next_fight = v.ready() && !v.rivals.is_empty() && !s.compact;
        py = if let Some(story) = story {
            a.story(top, story)
        } else if quiet {
            a.quiet(top, s.assist)
        } else if next_fight {
            a.next_fight(top, v, s.images.then_some(&mut self.images)) + 2
        } else {
            a.advice(v, s, &mut self.images, top, &mut steps)
        };
        let end_of_plan = py;
        // Agreeing that the turn is over needs no line of its own.
        let news = |x: &&Second| !next_fight || matches!(x, Second::Other { .. });
        if let Some(second) = (v.second.as_ref()).filter(|x| story.is_none() && !quiet && news(x)) {
            let images = s.images.then_some(&mut self.images);
            py = a.second(py, second, s.compact, images);
        }
        if s.images && story.is_none() && !quiet && !next_fight {
            let end = steps.first().map_or(end_of_plan, |v| v.0);
            steps.insert(0, (top, end, 0));
            for (start, end, index) in steps {
                let key = if index == 0 {
                    &v.advice.art
                } else if let Some(key) = v.plan_art.get(index) {
                    key
                } else {
                    continue;
                };
                if !key.is_empty() {
                    self.hits.push((
                        RECT {
                            left: x,
                            top: y + HEAD + start,
                            right: x + 378,
                            bottom: y + HEAD + end,
                        },
                        key.clone(),
                    ));
                }
            }
        }
        let advice_hits = self.hits.len();
        if s.compact && v.in_combat {
            let text = match v.odds {
                Some([w, t, l]) => format!(
                    "{} · {w}% win · {t}% tie · {l}% loss",
                    if v.team_odds { "Team" } else { "1v1" }
                ),
                None => v.advice.detail.clone(),
            };
            py += a.text(14, py, 350, 16, SPARK, true, &text) + 4;
        }
        // The game counts down on the right edge of the table. Leave it visible:
        // advice goes above it and the build guide below it.
        let clock = {
            let t = mechabob::table::Table {
                w: (screen.right - screen.left) as f64,
                h: (screen.bottom - screen.top) as f64,
                rows: &s.rows,
            };
            let spot = mechabob::table::Spot::Clock;
            let ((cx, cy), (rx, ry)) = (t.at(spot), t.reach(spot));
            RECT {
                left: r.left + design((cx - rx) as i32),
                top: r.top + design((cy - ry) as i32),
                right: r.left + design((cx + rx) as i32),
                bottom: r.top + design((cy + ry) as i32),
            }
        };
        let over = x < clock.right && x + ADVISOR_WIDTH > clock.left;
        let above = |py: i32| over && y + HEAD + py + 5 <= clock.top - 6;
        if !s.compact && story.is_none() {
            if v.plan.is_empty()
                && !quiet
                && (!v.in_combat || v.odds.is_none())
                && !v.advice.detail.is_empty()
            {
                py += a.text(16, py + 4, 346, 17, DIM, false, &v.advice.detail) + 6;
            }
            if s.focus || quiet {
                let danger = |k: &str| matches!(k, "RISK" | "CLEAVE");
                // The build panel underneath already shows the plan.
                let planned = self.pin_guide.is_some() || self.guide.is_some();
                let hint = if next_fight {
                    // Everything about buying and playing is over by now.
                    let find = |label| v.notes.iter().find(|(k, _)| k == label);
                    ["RISK", "CLEAVE", "ORDER"].into_iter().find_map(find)
                } else {
                    v.focus_hint()
                }
                .filter(|(k, _)| k != "PLAN" || !planned)
                .filter(|(k, _)| !quiet || danger(k))
                // The arrow on the table says it better.
                .filter(|(k, _)| k != "ORDER" || !s.guides || v.cues.is_empty());
                let held = |k: &str| !next_fight && matches!(k, "Hold" | "Locked");
                let hints: Vec<_> = (v.notes.iter().filter(|(k, _)| held(k)))
                    .chain(hint)
                    .collect();
                let mut first = true;
                for (label, msg) in hints {
                    let tone = match label.as_str() {
                        "Hold" | "RISK" | "CLEAVE" => RED,
                        "Locked" => GOLD,
                        _ => HUD_LILAC,
                    };
                    // General advice is not worth covering the clock for.
                    let h = a.insight_height(label, msg) + 6;
                    if tone == HUD_LILAC && above(py) && !above(py + h) {
                        continue;
                    }
                    if first {
                        a.rule(py + 2);
                        py += 7;
                        first = false;
                    }
                    py = a.insight(py, label, msg, tone);
                }
            } else {
                if !v.strength.is_empty() {
                    py += a.text(16, py, 346, 16, LIGHT, true, &v.strength) + 6;
                    if let Some(pct) = v.share {
                        let w = 346 * pct / 100;
                        a.round(16, py, 346, 6, 3, GOLD);
                        if w >= 6 {
                            a.round(16, py, w, 6, 3, MINT);
                        }
                        py += 9;
                        a.line(16, py, 180, 14, MINT, &format!("Your stats  {pct}%"));
                        a.line(
                            200,
                            py,
                            164,
                            14,
                            GOLD,
                            &format!("Rival stats  {}%", 100 - pct),
                        );
                        py += 25;
                    }
                }
                for (name, detail) in &v.notes {
                    if (name == "NEXT" && !v.plan.is_empty())
                        || (name == "PLAN"
                            && v.tabs[3].first().is_some_and(|p| p.title == "Build guide"))
                    {
                        continue;
                    }
                    let color = match name.as_str() {
                        "Hold" | "RISK" | "CLEAVE" => RED,
                        "Locked" | "AHEAD" | "POWER" => GOLD,
                        "DUOS" | "ALLY" | "TEAM" => HUD_LILAC,
                        _ => HUD_LILAC,
                    };
                    py = a.insight(py, name, detail, color);
                }
            }
            if v.stale_odds && v.odds.is_some() {
                py += a.text(
                    14,
                    py + 6,
                    350,
                    16,
                    GOLD,
                    true,
                    "Odds hidden · scouting is over two turns old",
                ) + 12;
            } else if let Some(odds) = v.odds {
                // The boards above already say how old the estimate is.
                let note = if next_fight { "" } else { &v.matchup };
                py = a.odds(py + 3, note, odds);
            }
            // Nice to know, but not worth covering the clock for before the turn is over.
            if let Some(pace) = v.pace.as_ref().filter(|_| s.pace && !quiet)
                && (next_fight || !above(py) || above(py + PACE))
            {
                py = a.pace(py + 6, pace, v.ready());
            }
        }
        let available = r.bottom - y - HEAD;
        let below = r.bottom - clock.bottom - 16;
        let split = above(py) && below >= 150;
        let guide = Surface::new(378, 400);
        let (height, targets) = if let Some(page) = self.pin_guide.as_ref().or(self.guide.as_ref())
            && available >= 180
        {
            let space = if split {
                below
            } else {
                available
                    - if v.in_combat {
                        (py + 18).min(available - 150)
                    } else {
                        130.min(available - 150)
                    }
            };
            guide.guide(
                page,
                &mut self.images,
                s.images,
                v.in_combat,
                self.pin_guide.is_some(),
                space.clamp(78, 395),
            )
        } else {
            (0, vec![])
        };
        let room = if split {
            available
        } else {
            (available - height - 8).max(1)
        };
        let shown = (py + 5).min(room);
        if height > 0 {
            let top = if split {
                clock.bottom + 8
            } else {
                y + HEAD + shown + 6
            };
            self.pinned.show(&guide, x, top, height);
            for (mut hit, key) in targets {
                hit.left += x;
                hit.right += x;
                hit.top += top;
                hit.bottom += top;
                self.hits.push((hit, key));
            }
        } else {
            self.pinned.hide();
        }
        self.advice_scroll.display(
            &self.advisor,
            &a,
            [x, y + HEAD],
            (py + 5).min(2400),
            room,
            format!("{}{}{}", v.advice.name, s.focus, s.compact),
        );
        for (hit, _) in &mut self.hits[..advice_hits] {
            hit.top = (hit.top - self.advice_scroll.offset).max(y + HEAD);
            hit.bottom = (hit.bottom - self.advice_scroll.offset).min(y + HEAD + shown);
        }
        let [x, y] = s.tracker.map(design);
        if s.enabled {
            let header = Surface::new(
                TRACKER_WIDTH,
                if self.browser.open { 600 } else { TRACK_HEAD },
            );
            let pages = &v.tabs[self.tab];
            self.index = self.index.min(pages.len().saturating_sub(1));
            let page = pages.get(self.index);
            let pin_button = page
                .filter(|_| self.tab == 3 && !self.browser.open)
                .and_then(pin_target)
                .map(|name| self.pin.as_deref() == Some(name));
            header.tracker_header(self.tab, self.index, pages, s.folded, pin_button);
            let browse = self.browser.open && !s.folded && !pages.is_empty();
            let h = if s.folded {
                NAV
            } else if browse {
                self.browser.draw(
                    &header,
                    self.tab,
                    self.index,
                    pages,
                    r.bottom - y,
                    s.images.then_some(&mut self.images),
                )
            } else {
                TRACK_HEAD
            };
            self.left.show(&header, x, y, h);
            if !s.folded && !browse {
                let panel = Surface::new(TRACKER_WIDTH, 3200);
                let short = r.bottom - y - TRACK_HEAD < 580;
                let first_hit = self.hits.len();
                let mut yy = 0;
                if let Some(page) = page
                    && self.tab == 4
                {
                    let (height, links) =
                        panel.rankings(pages, page, s.images.then_some(&mut self.images), short);
                    yy = height;
                    for (mut hit, id) in links {
                        hit.left += x;
                        hit.right += x;
                        hit.top += y + TRACK_HEAD;
                        hit.bottom += y + TRACK_HEAD;
                        self.hits.push((hit, id));
                    }
                } else if let Some(page) = page {
                    if self.tab == 0
                        && self.index == 0
                        && page.rows.iter().any(|item| {
                            matches!(item.display, TrackerRow::Standing { scout: Some(_), .. })
                        })
                    {
                        panel.line(
                            14,
                            5,
                            326,
                            15,
                            DIM,
                            "Hover a hero name to see their last board",
                        );
                        yy = 25;
                    }
                    for (row_index, item) in page.rows.iter().enumerate() {
                        let top = yy;
                        if let Some(end) = panel.special_row(
                            yy,
                            &item.display,
                            (&item.art, s.images.then_some(&mut self.images)),
                        ) {
                            yy = end;
                        } else if let Some((n, _)) = item.progress {
                            panel.text(
                                16,
                                yy + 4,
                                320,
                                14,
                                SPARK,
                                true,
                                if n == 0 {
                                    "Possible build"
                                } else {
                                    "On your board"
                                },
                            );
                            yy += 28;
                            yy += panel.title_block(16, yy, 320, 22, IVORY, &item.name) + 4;
                            let (reason, tactic) =
                                item.detail.split_once('\n').unwrap_or((&item.detail, ""));
                            yy += panel.text(16, yy, 320, 16, LIGHT, true, reason) + 6;
                            yy += panel.text(16, yy, 320, 16, DIM, false, tactic) + 6;
                            if page.rows.iter().any(|r| r.target.is_some()) {
                                panel.text(16, yy, 320, 14, DIM, true, "Full build");
                                yy += 23;
                            }
                        } else {
                            let locations = if self.tab == 3
                                && item.target.as_ref().is_some_and(|v| v.2.is_empty())
                            {
                                v.build_state
                                    .as_deref()
                                    .or(self.last_shop.as_deref())
                                    .map(|s| build_locations(s, &item.name))
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            };
                            let live =
                                !locations.is_empty() || item.target.as_ref().is_some_and(|v| v.3);
                            // The gallery shows whole cards, everything else faces.
                            let whole = self.tab == 2;
                            let art_h = if whole { 76 } else { 46 };
                            let ground = if live { DEEP } else { BG };
                            let art = s.images
                                && !item.art.is_empty()
                                && if whole {
                                    self.images.read_on(&item.art, 50, art_h, ground).is_some()
                                } else {
                                    self.images.face(&item.art).is_some()
                                };
                            let left = match (art, whole) {
                                (true, true) => 72,
                                (true, false) => 62,
                                _ => 16,
                            };
                            let width = TRACKER_WIDTH - left - 16;
                            let (title, stat) = if self.tab == 2 {
                                item.name.rsplit_once(" · ").unwrap_or((&item.name, ""))
                            } else {
                                (item.name.as_str(), "")
                            };
                            let title_w = width - if stat.is_empty() { 0 } else { 63 };
                            let title_h = panel
                                .text(370, 0, title_w, 17, LIGHT, true, title)
                                .max(if stat.is_empty() { 0 } else { 25 });
                            let detail = if let Some((tier, key, loc, _)) = &item.target {
                                let role = if *key { "Key card" } else { "Support" };
                                let mut text = if *tier > 0 {
                                    format!("Tier {tier} · {role}")
                                } else {
                                    role.into()
                                };
                                let suffix = if loc.is_empty() { &locations } else { loc };
                                if !suffix.is_empty() {
                                    text += &format!(
                                        " · {}",
                                        suffix
                                            .replace("Upgrade 1 more tier", "Tier +1")
                                            .replace("Upgrade 2 more tiers", "Tier +2")
                                            .replace("In your tier range", "Available now")
                                    );
                                }
                                text
                            } else {
                                item.detail.clone()
                            };
                            let detail_h = if detail.is_empty() {
                                0
                            } else {
                                panel.text(370, 0, width, 16, DIM, false, &detail) + 2
                            };
                            let height =
                                (title_h + detail_h + 10).max(if art { art_h + 4 } else { 32 });
                            yy += 4;
                            panel.row_tile(yy, height, live);
                            if art && whole {
                                panel.art(
                                    &mut self.images,
                                    &item.art,
                                    15,
                                    yy + (height - art_h) / 2,
                                    50,
                                    art_h,
                                );
                            } else if art {
                                let metal = match &item.target {
                                    Some((_, true, _, _)) => pieces::Metal::Gold,
                                    Some(_) => pieces::Metal::Silver,
                                    None => pieces::Metal::Iron,
                                };
                                let at = (36., yy as f32 + height as f32 / 2.);
                                panel.medal(&mut self.images, &item.art, at, 17.5, metal, None);
                            }
                            let text_y = yy + (height - title_h - detail_h) / 2;
                            panel.text(
                                left,
                                text_y,
                                title_w,
                                17,
                                if live { SPARK } else { LIGHT },
                                true,
                                title,
                            );
                            if !stat.is_empty() {
                                panel.pill(
                                    278,
                                    text_y,
                                    56,
                                    if stat.ends_with('g') { GOLD } else { LIGHT },
                                    stat,
                                );
                            }
                            if detail_h > 0 {
                                panel.text(
                                    left,
                                    text_y + title_h + 2,
                                    width,
                                    16,
                                    if let Some((_, key, _, _)) = &item.target {
                                        if *key { GOLD } else { HUD_SILVER }
                                    } else if live {
                                        SPARK
                                    } else {
                                        DIM
                                    },
                                    false,
                                    &detail,
                                );
                            }
                            yy += height;
                        }
                        if matches!(item.display, TrackerRow::Standing { scout: Some(_), .. }) {
                            self.scout_hits.push((
                                RECT {
                                    left: x + 47,
                                    top: y + TRACK_HEAD + top + 6,
                                    right: x + TRACKER_WIDTH,
                                    bottom: y + TRACK_HEAD + yy,
                                },
                                row_index,
                            ));
                        }
                        if s.images && !item.art.is_empty() {
                            self.hits.push((
                                RECT {
                                    left: x,
                                    top: y + TRACK_HEAD + top,
                                    right: x + TRACKER_WIDTH,
                                    bottom: y + TRACK_HEAD + yy,
                                },
                                item.art.clone(),
                            ))
                        }
                    }
                }
                if yy == 0 {
                    yy = panel.text(12, 12, 292, 14, DIM, false, "Waiting for match data") + 24
                }
                self.panel_scroll.display(
                    &self.tracker,
                    &panel,
                    [x, y + TRACK_HEAD],
                    (yy + 5).min(3200),
                    r.bottom - y - TRACK_HEAD,
                    format!("{}/{}", self.tab, self.index),
                );
                for hit in self.hits[first_hit..]
                    .iter_mut()
                    .map(|(r, _)| r)
                    .chain(self.scout_hits.iter_mut().map(|(r, _)| r))
                {
                    hit.top = (hit.top - self.panel_scroll.offset).max(y + TRACK_HEAD);
                    hit.bottom = (hit.bottom - self.panel_scroll.offset).min(r.bottom);
                }
            } else {
                self.tracker.hide()
            }
        } else {
            self.left.hide();
            self.tracker.hide()
        }
        let mut used = 0;
        let demo;
        let badges = if let Some(z) = self.align {
            let n = [7, 7, 5, 3, 4, 5][z];
            demo = (1..=n)
                .map(|i| Badge {
                    zone: z,
                    count: n as usize,
                    slot: i,
                    grade: None,
                    outlook: None,
                    role: None,
                    label: ["Shop", "Board", "Hand", "Offers", "Heroes", "Timewarp"][z].into(),
                    note: String::new(),
                })
                .collect::<Vec<_>>();
            &demo[..]
        } else if game && s.show {
            if s.key_alerts || self.pin.is_some() {
                self.pin_badges.as_deref().unwrap_or(&v.badges)
            } else {
                &v.badges
            }
        } else {
            &[]
        };
        for badge in badges {
            let enemy = badge.note == "enemy";
            let z = badge.zone;
            if self.align.is_none() && (enemy && !s.threats || z >= 3 && !s.picks) {
                continue;
            }
            let role = badge.role;
            let mut label = badge.label.as_str();
            if self.align.is_none() && !enemy {
                if quiet {
                    if z >= 3 {
                        continue;
                    }
                    label = hush(label);
                } else if s.guides {
                    label = mechabob::marks::beside(&v.cues, z, badge.slot, label);
                }
            }
            let simple = s.focus && !enemy && z < 2 && self.align.is_none();
            if simple {
                if !matches!(label, "BUY · TRIPLE" | "BUY · PAIR") {
                    label = label.split(" · ").next().unwrap_or("");
                }
                if label.starts_with('#')
                    || label == "PAIR" && role.is_none()
                    || matches!(label, "" | "ALLY PAIR" | "CORE" | "SUPPORT" | "SPLASH")
                {
                    if role.is_none() {
                        continue;
                    }
                    label = "";
                }
            }
            if !s.extras {
                if label.starts_with('#')
                    || matches!(
                        label,
                        "PASS" | "TRIPLE" | "PAIR" | "CORE" | "ALLY PAIR" | "SUPPORT"
                    )
                {
                    label = ""
                } else if label == "BUY → PASS" {
                    label = "BUY"
                } else {
                    label = label.split(" · ").next().unwrap_or("")
                }
            }
            if s.focus && matches!(label, "CORE" | "SUPPORT") {
                label = "";
            }
            let note = if !simple && s.metrics && !enemy && (!s.focus || badge.note.contains("pp"))
            {
                badge.note.trim()
            } else {
                ""
            };
            let grade = badge.grade.filter(|_| s.grades && !simple);
            let info = badge.outlook.as_ref().filter(|_| s.outlook && !s.focus);
            if role.is_none()
                && label.is_empty()
                && note.is_empty()
                && grade.is_none()
                && info.is_none()
            {
                continue;
            }
            let shop = matches!(z, 0 | mechabob::view::WARP_ZONE) && !enemy;
            let [cx, cy, space] = if enemy && s.rows[0] == Settings::default().rows[0] {
                [500, 302, 140]
            } else {
                s.row(z)
            };
            let d = badge.slot as f64 - (badge.count as f64 + 1.) / 2.;
            let step = space as f64;
            let scale = (r.bottom - r.top).min((r.right - r.left) * 3 / 4) as f64 / 1000.;
            let x = r.left + (r.right - r.left) * cx / 1000 + (d * step * scale).round() as i32;
            let y = r.top + (r.bottom - r.top) * cy / 1000;
            let color = if enemy || matches!(label, "SELL" | "DISCARD" | "SPLASH") {
                RED
            } else if label == "TARGET" || label == "FREEZE" {
                HUD_SILVER
            } else if label.contains("PASS") || label.contains("ALLY") {
                0xffaed1
            } else if matches!(label, "PAIR" | "TRIPLE" | "CORE" | "") {
                GOLD
            } else {
                SPARK
            };
            let limit = ((step * scale).floor() as i32 - 6).clamp(54, 180);
            let mut b = Surface::marker(limit);
            let mut lines = Vec::new();
            if !note.is_empty() {
                lines.push((note.to_owned(), LIGHT));
            }
            if let Some(info) = info {
                lines.push((format!("Now {}", info.now), LIGHT));
                let shade = if info.later.starts_with("Ally") {
                    HUD_LILAC
                } else if info.later == "?" {
                    DIM
                } else {
                    SPARK
                };
                lines.push((format!("Later {}", info.later), shade));
            }
            let slot = (!simple && (!label.is_empty() || grade.is_some() || !lines.is_empty()))
                .then_some(badge.slot);
            let hh = b.card_marker(label, color, slot, grade, role, &lines);
            let w = b.width;
            if used == self.badges.len() {
                self.badges.push(Window::new("Card marker", true))
            }
            // Shop labels sit above the tier gem.
            let top = if shop {
                y - (93. * scale).round() as i32 - hh - 3
            } else {
                y - hh / 2
            };
            self.badges[used].show(&b, x - w / 2, top, hh);
            used += 1
        }
        for w in &self.badges[used..] {
            w.hide()
        }
    }
    /// Whether one of the panels lies under this point.
    unsafe fn on_panel(&self, pt: POINT) -> bool {
        [
            &self.right,
            &self.left,
            &self.advisor,
            &self.tracker,
            &self.pinned,
            &self.counter,
            &self.preview,
            &self.scout_panel,
        ]
        .into_iter()
        .any(|w| {
            let mut r: RECT = std::mem::zeroed();
            IsWindowVisible(w.0) != 0 && GetWindowRect(w.0, &mut r) != 0 && PtInRect(&r, pt) != 0
        })
    }
    /// Marks and answers on the table. Returns true while something still moves.
    unsafe fn layer(
        &mut self,
        v: &View,
        screen: &RECT,
        cat: &Catalog,
        now: f64,
        pointer: Option<POINT>,
        live: bool,
    ) -> bool {
        let pin = self.pin.as_ref();
        let scene = guides::Scene {
            v,
            settings: &self.settings,
            screen: *screen,
            now,
            speaks: self.speaks,
            live: live && self.align.is_none(),
            pin: cat.builds.iter().find(|b| Some(&b.name) == pin),
            pointer: pointer.filter(|p| !self.on_panel(*p)),
        };
        self.guides.update(&scene, &mut self.images)
    }
    unsafe fn tooltip(&mut self, screen: &RECT, pt: POINT, cat: &Catalog, v: &View) {
        let r = &design_rect(screen);
        let pt = POINT {
            x: design(pt.x),
            y: design(pt.y),
        };
        let in_board = self.scout_area.filter(|(area, _)| PtInRect(area, pt) != 0);
        let active = self
            .scout_hits
            .iter()
            .find(|(rect, _)| PtInRect(rect, pt) != 0)
            .or_else(|| {
                self.scout_hits
                    .iter()
                    .find(|(_, i)| in_board.is_some_and(|(_, idx)| idx == *i))
            });
        let mut over_cards = false;
        if let Some((anchor, index)) = active
            && let Some(TrackerRow::Standing {
                scout: Some(board),
                age,
                tribe,
                ..
            }) = v.tabs[0]
                .first()
                .and_then(|p| p.rows.get(*index))
                .map(|r| &r.display)
        {
            let (anchor, index) = (*anchor, *index);
            let key = format!(
                "board/{}/{}/{}/{}/{}/{}/{}",
                index, board.hero, board.turn, age, anchor.left, anchor.top, self.settings.images
            );
            if self.scout_key != key {
                self.scout_panel.hide();
                self.scout_area = None;
                self.scout_key = key.clone();
            }
            over_cards = self.scout_area.is_some() && in_board.is_some_and(|(_, i)| i == index);
            if !over_cards {
                if self.hover != key {
                    self.hover = key;
                    self.since = Instant::now();
                    self.preview.hide();
                }
                if self.since.elapsed().as_millis() > 220
                    && IsWindowVisible(self.scout_panel.0) == 0
                {
                    self.show_scout(r, &anchor, board, *age, tribe, index);
                }
                return;
            }
            if IsWindowVisible(self.scout_panel.0) == 0 {
                self.show_scout(r, &anchor, board, *age, tribe, index);
            }
        } else if self.scout_area.take().is_some() {
            self.scout_panel.hide();
            self.scout_cards.clear();
        }

        let key = if self.settings.previews && self.settings.images {
            let hits = if over_cards {
                &self.scout_cards
            } else {
                &self.hits
            };
            hits.iter()
                .find(|(b, _)| PtInRect(b, pt) != 0)
                .map(|x| x.1.as_str())
                .unwrap_or("")
        } else {
            ""
        };
        if self.hover != key {
            self.hover = key.into();
            self.since = Instant::now();
            self.preview.hide()
        }
        if !key.is_empty()
            && self.since.elapsed().as_millis() > 220
            && IsWindowVisible(self.preview.0) == 0
        {
            let cards = cat.previews(key);
            if cards.is_empty() {
                return;
            }
            let room = (pt.x - r.left).max(r.right - pt.x) - 28;
            let cols = cards.len().min(4).min((room / 160).max(1) as usize);
            let rows = cards.len().div_ceil(cols) as i32;
            let cell = (room / cols as i32).clamp(100, 236);
            let w = cell * cols as i32;
            let max_h = (r.bottom - r.top).max(1);
            let canvas = Surface::new(w, max_h);
            let mut h = 0;
            for group in cards.chunks(cols) {
                let mut bottom = h;
                for (i, p) in group.iter().enumerate() {
                    let d = p.card;
                    let x = cell * i as i32 + 12;
                    let width = cell - 24;
                    let color = if p.label.starts_with("Golden") {
                        GOLD
                    } else {
                        HUD_SILVER
                    };
                    let mut y = h + 9;
                    y += canvas.text(x, y, width, 14, color, true, p.label) + 2;
                    y += canvas.title_block(x, y, width, 20, IVORY, &d.name) + 4;
                    // Reserve the actual wrapped text height before fitting a full card.
                    let stats = p.stats();
                    let notes = canvas.text(w + 1, 0, width, 14, color, true, &stats)
                        + canvas.text(w + 1, 0, width, 15, LIGHT, false, &d.text);
                    let ih = (max_h / rows - (y - h) - notes - 19).clamp(0, 310);
                    if ih > 60
                        && let Some(im) = self.images.read(&d.card_id, width, ih)
                    {
                        let actual = design(im.height() as i32);
                        canvas.art(&mut self.images, &d.card_id, x, y, width, ih);
                        y += actual + 4;
                    }
                    y += canvas.text(x, y, width, 14, color, true, &stats) + 4;
                    y += canvas.text(x, y, width, 15, LIGHT, false, &d.text) + 11;
                    bottom = bottom.max(y);
                }
                h = bottom;
            }
            let h = h.min(max_h);
            let x = if pt.x < (r.right + r.left) / 2 {
                pt.x + 20
            } else {
                pt.x - w - 20
            };
            self.preview.show(
                &canvas,
                x.max(r.left).min((r.right - w).max(r.left)),
                (pt.y - h / 2).min(r.bottom - h).max(r.top),
                h,
            )
        }
    }
}
unsafe fn menu(win: HWND, pt: POINT, items: &[String]) -> usize {
    let m = CreatePopupMenu();
    for (i, name) in items.iter().enumerate() {
        AppendMenuW(
            m,
            MF_STRING
                | if i > 0 && i % 25 == 0 {
                    MF_MENUBARBREAK
                } else {
                    0
                },
            i + 1,
            wide(name).as_ptr(),
        );
    }
    let choice = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        win,
        null(),
    ) as usize;
    DestroyMenu(m);
    choice
}
impl Ui {
    unsafe fn options(&mut self, win: HWND, pt: POINT, cat: &Catalog) {
        let s = &mut self.settings;
        let mut flags = [
            ("Focus view", &mut s.focus),
            ("Keep visible when unfocused", &mut s.keep_visible),
            ("Tracker", &mut s.enabled),
            ("Turn and resources", &mut s.counters),
            ("Average board of the turn", &mut s.pace),
            ("Second opinion", &mut s.second),
            ("Artwork", &mut s.images),
            ("Card previews", &mut s.previews),
            ("Card badges", &mut s.show),
            ("Key cards before pinning", &mut s.key_alerts),
            ("Pairs and passes", &mut s.extras),
            ("Fit and win changes", &mut s.metrics),
            ("Enemy threats", &mut s.threats),
            ("Choice ranks", &mut s.picks),
            ("Solo shop grades", &mut s.grades),
            ("Now and later", &mut s.outlook),
            ("Moves on the table", &mut s.guides),
            ("Answers when you point at a card", &mut s.ask),
            ("Last call before the shop closes", &mut s.last_call),
            ("Flash triples and key cards", &mut s.flash),
            ("Sound for flashed cards", &mut s.sound),
            ("Hotkeys · Ctrl+Shift+A, B, F, W, ← →", &mut s.hotkeys),
        ];
        const SIZES: [i32; 6] = [80, 90, 100, 115, 130, 150];
        let mut items: Vec<_> = flags
            .iter()
            .map(|(name, on)| format!("{}  {name}", if **on { "✓" } else { "  " }))
            .collect();
        items.extend(
            [
                if self.align.is_some() {
                    "Done aligning"
                } else {
                    "Align badges…"
                },
                "Partner build…",
                "When to help…",
                "Panel size…",
                "Reset layout",
                "Control Centre",
                if self.rehearsal {
                    "Close the rehearsal"
                } else {
                    "Exit MechaBob"
                },
            ]
            .map(String::from),
        );
        let choice = menu(win, pt, &items);
        let extra = choice.saturating_sub(flags.len());
        match choice {
            n if (1..=flags.len()).contains(&n) => {
                let v = &mut flags[n - 1].1;
                **v = !**v
            }
            _ if extra == 1 && self.align.is_some() => self.align = None,
            _ if extra == 1 => {
                let i = menu(
                    win,
                    pt,
                    &["Shop", "Board", "Offers", "Heroes", "Timewarp"].map(String::from),
                );
                self.align = i
                    .checked_sub(1)
                    .and_then(|j| [0, 1, 3, 4, 5].get(j).copied())
            }
            _ if extra == 2 => {
                let mut names = vec!["Automatic".to_string()];
                names.extend(cat.builds.iter().map(|b| b.name.clone()));
                let n = menu(win, pt, &names);
                if n > 0 {
                    self.manual = n.checked_sub(2)
                }
            }
            _ if extra == 3 => {
                let all = mechabob::moment::Assist::ALL;
                let names = all
                    .map(|a| format!("{}  {}", if a == s.assist { "✓" } else { "  " }, a.title()));
                if let Some(&a) = menu(win, pt, &names)
                    .checked_sub(1)
                    .and_then(|i| all.get(i))
                {
                    s.assist = a;
                }
            }
            _ if extra == 4 => {
                let i = menu(
                    win,
                    pt,
                    &SIZES.map(|n| format!("{}  {n}%", if n == s.size { "✓" } else { "  " })),
                );
                if let Some(&n) = i.checked_sub(1).and_then(|i| SIZES.get(i)) {
                    s.size = n;
                }
            }
            _ if extra == 5 => {
                *s = Settings::default();
                self.align = None
            }
            _ if extra == 6 => {
                let _ = launch("centre");
            }
            _ if extra == 7 => PostQuitMessage(0),
            _ => {}
        }
    }
}
// Detached helper exits after publishing its report, even if the game closes.
fn schedule_review(root: &Path) {
    if let Err(err) = launch("combat-auto") {
        let _ = fs::write(root.join("combat-check-error.txt"), err.to_string());
    }
}
pub fn recover(cat: Arc<Catalog>, root: &Path, logs: &Path) {
    if env::var_os("BOBAI_CENTRE_TEST").is_some() || env::var_os("BOBAI_PREVIEW_DIR").is_some() {
        return;
    }
    let root = root.to_owned();
    let logs = logs.to_owned();
    thread::spawn(move || {
        loop {
            let result = mechabob::history::History::open(&root).and_then(|mut db| {
                let result = db.catch_up(&logs, &cat);
                if db.take_review_request() || mechabob::regression::due(&root) {
                    schedule_review(&root);
                }
                result
            });
            if let Err(err) = result {
                let _ = fs::write(root.join("recovery-error.txt"), err.to_string());
            } else if root.join("recovery-error.txt").exists() {
                let _ = fs::write(root.join("recovery-error.txt"), "");
            }
            thread::sleep(Duration::from_secs(120))
        }
    });
}
/// What Duos Link shows a partner. Nothing is shared outside recruitment.
fn shared(v: &View, idle: bool, root: &Path, cat: &Catalog) -> Option<mechabob::link::Share> {
    let s = v
        .build_state
        .as_deref()
        .filter(|s| !idle && matches!(s.phase.as_str(), "recruit" | "pick"))?;
    mechabob::link::Share::new(s, v.plan.first(), playing(s, root, cat).as_deref())
}
/// The build this board is heading for. A pinned one always counts.
fn playing(s: &State, root: &Path, cat: &Catalog) -> Option<String> {
    load_pin(root, cat)
        .or_else(|| mechabob::planner::fit(&s.board, cat).map(|(b, _)| b.name.clone()))
}
/// Tell the drawing thread that new advice is waiting.
unsafe fn wake(thread: u32) {
    PostThreadMessageW(thread, WM_NULL, 0, 0);
}
/// Shortcuts exist only while Hearthstone is in front, so other apps keep them.
struct Hotkeys(bool);
impl Hotkeys {
    const HIDE: usize = 1;
    const FOCUS: usize = 2;
    const NEXT: usize = 3;
    const PREVIOUS: usize = 4;
    const ASSIST: usize = 5;
    /// W for wrong.
    const FLAG: usize = 6;
    const KEYS: [(usize, u32); 6] = [
        (Self::ASSIST, b'A' as u32),
        (Self::HIDE, b'B' as u32),
        (Self::FOCUS, b'F' as u32),
        (Self::FLAG, b'W' as u32),
        (Self::NEXT, VK_RIGHT as u32),
        (Self::PREVIOUS, VK_LEFT as u32),
    ];
    unsafe fn set(&mut self, on: bool) {
        if self.0 == on {
            return;
        }
        self.0 = on;
        for (id, key) in Self::KEYS {
            if on {
                // Another program may already own a combination. Skip that one.
                RegisterHotKey(
                    null_mut(),
                    id as i32,
                    MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                    key,
                );
            } else {
                UnregisterHotKey(null_mut(), id as i32);
            }
        }
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        unsafe { self.set(false) }
    }
}
/// Play a recorded game again with the overlay on top.
pub fn rehearse(
    cat: Catalog,
    game: mechabob::rehearsal::Game,
    turn: i32,
    root: &Path,
) -> Result<()> {
    run_with(cat, PathBuf::new(), root, Some((game, turn)))
}
pub fn run(cat: Catalog, logs: PathBuf, root: &Path) -> Result<()> {
    run_with(cat, logs, root, None)
}
fn run_with(
    cat: Catalog,
    logs: PathBuf,
    root: &Path,
    game: Option<(mechabob::rehearsal::Game, i32)>,
) -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = if env::var_os("BOBAI_PREVIEW_DIR").is_some() {
            "Local\\BobAI.Preview"
        } else if game.is_some() {
            "Local\\BobAI.Rehearsal"
        } else {
            "Local\\BobAI.Rust"
        };
        let mut tries = 0;
        let lock = loop {
            let lock = CreateMutexW(null(), 0, wide(name).as_ptr());
            if lock.is_null() {
                anyhow::bail!("Could not create instance lock")
            }
            if GetLastError() != ERROR_ALREADY_EXISTS {
                break lock;
            }
            CloseHandle(lock);
            // Another game to rehearse takes the place of the one that is open.
            if game.is_none() || tries == 50 {
                return Ok(());
            }
            if tries == 0 {
                stand_in::close();
            }
            tries += 1;
            thread::sleep(Duration::from_millis(100));
        };
        let cat = Arc::new(cat);
        let stand_in = game
            .map(|(game, turn)| stand_in::Show::open(game, turn, cat.clone(), root))
            .transpose()?;
        let rehearsal = stand_in.is_some();
        let logs = stand_in.as_ref().map_or(logs, |s| s.log.clone());
        let class = wide(class());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.lpszClassName = class.as_ptr();
        wc.hInstance = GetModuleHandleW(null());
        wc.hIcon = app_icon(GetSystemMetrics(SM_CXICON));
        ensure!(!wc.hIcon.is_null(), "Missing MechaBob application icon");
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        ensure!(RegisterClassW(&wc) != 0, "Cannot register overlay window");
        let cfg = root.with_file_name("overlay-rust.json");
        let mut ui = Ui::new(Settings::load(&cfg), Images::new(root, &cat));
        ui.rehearsal = rehearsal;
        let library = library(&cat);
        let duos_only = mechabob::history::History::open(root)
            .and_then(|db| db.recent())
            .is_ok_and(|g| mechabob::insights::duos_only(&g));
        if let Some(folder) = env::var_os("BOBAI_PREVIEW_DIR") {
            return preview(&mut ui, &cat, &logs, Path::new(&folder), root);
        }
        ui.pin = load_pin(root, &cat);
        ui.flags = mechabob::flags::Book::open(root);
        if !rehearsal {
            recover(cat.clone(), root, &logs);
        }
        let mut paused = false;
        let supervised = env::args().nth(1).as_deref() == Some("game-worker");
        let mut supervisor_check = Instant::now();
        let (tx, rx) = mpsc::channel();
        let (send, commands) = mpsc::channel::<Option<usize>>();
        let wanted = Arc::new(AtomicBool::new(ui.settings.second));
        let second = wanted.clone();
        let worker = cat.clone();
        let cache = root.to_owned();
        let main_thread = GetCurrentThreadId();
        thread::spawn(move || {
            let mut db = mechabob::history::History::open(&cache);
            let mut profile = mechabob::endgame::Profile::default();
            let mut saved = vec![];
            let mut synced = None;
            let mut tail = Tail::default();
            tail.parser.recording = true;
            let mut manual = None;
            let mut reviews_page = Page::default();
            let mut story = None;
            let mut history = (0, 0, 0);
            let mut force = true;
            // A partner must never see a board from a rehearsal.
            let mut link = (!rehearsal).then(|| mechabob::link::Runner::new(&cache));
            let mut book = mechabob::notes::Book::open(&cache);
            let mut recall = mechabob::notes::Recall::default();
            let mut read = Instant::now();
            let mut pace = mechabob::log::Pace::default();
            let mut hold = mechabob::view::Hold::default();
            let mut follow = mechabob::view::Follow::default();
            let mut thinker: Option<mechabob::second::Thinker> = None;
            loop {
                if second.load(Ordering::Relaxed) != thinker.is_some() {
                    thinker = thinker
                        .is_none()
                        .then(|| mechabob::second::Thinker::new(worker.clone(), || {}));
                    force = true;
                }
                force |= thinker.as_mut().is_some_and(|t| t.poll());
                let partner = link.as_mut().and_then(|l| l.poll(&worker));
                if partner.as_ref().map(|l| l.version)
                    != tail.parser.linked.as_ref().map(|l| l.version)
                {
                    tail.parser.linked = partner;
                    force = true;
                }
                if let Ok(m) = commands.try_recv() {
                    manual = m;
                    force = true
                }
                if read.elapsed() > Duration::from_secs(1) {
                    read = Instant::now();
                    force |= book.refresh();
                }
                let polled = tail.poll(&logs, &worker);
                let changed = polled.as_ref().is_ok_and(|c| *c);
                let now = Instant::now();
                let ready = pace.ready(changed, tail.parser.fighting(), now);
                force |= hold.stale(now);
                match polled {
                    Ok(_) if ready || force => {
                        let p = &tail.parser;
                        let mut v = mechabob::view::live_view(
                            p,
                            &worker,
                            tail.idle,
                            manual,
                            Some(&profile),
                        );
                        if let Some(held) = hold.instead(p.games, &v, now) {
                            if tx.send((p.games, held)).is_err() {
                                break;
                            }
                            wake(main_thread);
                            force = false;
                            thread::sleep(mechabob::log::Pace::LOOK);
                            continue;
                        }
                        if let Some(link) = link.as_ref().filter(|l| l.active()) {
                            link.send(shared(&v, tail.idle, &cache, &worker));
                        }
                        let key = (
                            tail.path().to_owned(),
                            p.completed.len(),
                            p.completed.last().map(|r| (r.start.clone(), r.place)),
                        );
                        if synced.as_ref() != Some(&key) {
                            // The game is in the history already.
                            let games: &[_] = if rehearsal { &[] } else { &p.completed };
                            let result = db.as_mut().map_err(|e| e.to_string()).and_then(|db| {
                                db.save(tail.path(), games)
                                    .and_then(|_| {
                                        if db.take_review_request() {
                                            schedule_review(&cache);
                                        }
                                        db.recent()
                                    })
                                    .map_err(|e| e.to_string())
                            });
                            match result {
                                Ok(games) => {
                                    if let Ok(db) = db.as_ref()
                                        && let Ok(records) = db.recordings()
                                    {
                                        profile = mechabob::endgame::Profile::learn(&records);
                                    }
                                    story = p.completed.last().map(|game| {
                                        let lesson = db
                                            .as_ref()
                                            .ok()
                                            .and_then(|db| db.recordings().ok())
                                            .and_then(|r| mechabob::insights::lesson(&r));
                                        mechabob::story::Story::tell(game, lesson.as_ref(), &worker)
                                    });
                                    saved = run_pages(&games, &worker);
                                    if let Some(r) =
                                        p.completed.last().filter(|r| !r.tape.steps.is_empty())
                                    {
                                        saved.push(Page {
                                            title: "Last game review".into(),
                                            rows: r
                                                .tape
                                                .position_reviews(&worker)
                                                .into_iter()
                                                .map(|v| v.label)
                                                .chain(r.tape.report())
                                                .map(|line| {
                                                    let (name, detail) = line
                                                        .split_once(" · ")
                                                        .unwrap_or(("Review", &line));
                                                    Row {
                                                        name: name.into(),
                                                        detail: detail.into(),
                                                        ..Default::default()
                                                    }
                                                })
                                                .collect(),
                                        });
                                    }
                                    synced = Some(key)
                                }
                                Err(e) => v.tabs[5].insert(
                                    0,
                                    Page {
                                        title: "History unavailable".into(),
                                        rows: vec![Row {
                                            name: "Local database".into(),
                                            detail: e,
                                            ..Default::default()
                                        }],
                                    },
                                ),
                            }
                        }
                        if !tail.idle
                            && let Some(s) = p.displayed_state(&worker)
                        {
                            profile.apply(&mut v, &s, p);
                            let build = (!book.notes.is_empty())
                                .then(|| playing(&s, &cache, &worker))
                                .flatten();
                            v.reminders = recall.now(&book.notes, &s, build.as_deref());
                        }
                        if let Some(thinker) = &mut thinker {
                            v.second = match &v.build_state {
                                Some(s) if !tail.idle => thinker.ask(s, &v.ally, &v.plan),
                                _ => {
                                    thinker.rest();
                                    None
                                }
                            };
                        }
                        if v.context.is_empty() {
                            v.story = story.clone();
                        }
                        if !saved.is_empty() {
                            if p.results.is_empty() {
                                v.tabs[5].retain(|p| p.title != "This session");
                            }
                            v.tabs[5].splice(0..0, saved.iter().cloned());
                        }
                        if history != (p.games, p.history.len(), p.teams.len()) {
                            history = (p.games, p.history.len(), p.teams.len());
                            reviews_page = reviews(p, &worker)
                        }
                        if !reviews_page.rows.is_empty() {
                            v.tabs[5].push(reviews_page.clone())
                        }
                        hold.keep(p.games, &v);
                        follow.keep(p.games, &v);
                        if tx.send((p.games, v)).is_err() {
                            break;
                        }
                        wake(main_thread);
                        force = false;
                    }
                    Err(_) if !force => {
                        let mut v = View::default();
                        v.advice.name = "Reconnecting to the game log".into();
                        let _ = tx.send((0, v));
                        wake(main_thread);
                        force = true
                    }
                    Ok(_) => {
                        if let Some(v) = follow.moved(&tail.parser, &worker, now) {
                            if tx.send((tail.parser.games, v)).is_err() {
                                break;
                            }
                            wake(main_thread);
                        }
                    }
                    _ => {}
                }
                thread::sleep(mechabob::log::Pace::LOOK)
            }
        });
        let mut v = View::default();
        v.advice.name = "Reading the game log…".into();
        let mut dirty = true;
        let mut visible = false;
        let mut drag = None;
        let mut old_rect = [0; 4];
        let mut game_no = 0;
        let mut settings_time = fs::metadata(&cfg).and_then(|m| m.modified()).ok();
        let mut last_check = Instant::now();
        let mut last_art = Instant::now();
        let mut hotkeys = Hotkeys(false);
        let mut hidden = false;
        let mut busy = false;
        'app: loop {
            if supervised && supervisor_check.elapsed() >= Duration::from_secs(3) {
                if tray::status() == "Tracker off" {
                    break;
                }
                supervisor_check = Instant::now();
            }
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'app;
                }
                if msg.message == tray::PAUSE {
                    paused = msg.wParam != 0;
                    continue;
                }
                if msg.message == WM_HOTKEY {
                    match msg.wParam {
                        Hotkeys::HIDE if supervised => tray::control(),
                        Hotkeys::HIDE => hidden = !hidden,
                        Hotkeys::FOCUS => {
                            ui.settings.focus = !ui.settings.focus;
                            ui.settings.compact = false;
                        }
                        Hotkeys::ASSIST => {
                            ui.settings.assist = ui.settings.assist.next();
                            let title = ui.settings.assist.title();
                            ui.notice = Some((title.into(), Instant::now()));
                        }
                        Hotkeys::FLAG => ui.flag(&v),
                        key => ui.cycle(&v, key == Hotkeys::NEXT),
                    }
                    ui.store(&cfg);
                    dirty = true;
                    continue;
                }
                let left = msg.hwnd == ui.left.0;
                let grip = [
                    (msg.lParam as i16) as i32,
                    ((msg.lParam >> 16) as i16) as i32,
                ];
                let [x, y] = grip.map(design);
                let n = v.tabs[ui.tab].len().max(1);
                if left || msg.hwnd == ui.right.0 {
                    match msg.message {
                        WM_LBUTTONDOWN => {
                            if left && y >= NAV {
                                if ui.tab == 3
                                    && !ui.browser.open
                                    && (173..239).contains(&x)
                                    && y < TRACK_HEAD
                                    && v.tabs[3].get(ui.index).and_then(pin_target).is_some()
                                {
                                    if let Err(err) = ui.toggle_pin(&v, &cat, root) {
                                        eprintln!("Pin change failed · {err}");
                                    }
                                } else if ui.tab == 4 {
                                    ui.index = meta::select(&v.tabs[4], ui.index, x);
                                } else if ui.browser.open && y >= TRACK_HEAD {
                                    if let Some(choice) = ui.browser.click(x, y) {
                                        ui.index = choice;
                                    }
                                } else if x < 30 {
                                    ui.browser.open = false;
                                    ui.index = (ui.index + n - 1) % n
                                } else if x > TRACKER_WIDTH - 31 {
                                    ui.browser.open = false;
                                    ui.index = (ui.index + 1) % n
                                } else if n > 1 {
                                    ui.browser.toggle(ui.tab, ui.index, &v.tabs[ui.tab]);
                                }
                            } else if left && x >= 22 + 6 * TAB_WIDTH {
                                ui.browser.open = false;
                                ui.settings.folded = !ui.settings.folded
                            } else if left && x >= 22 {
                                ui.last_page[ui.tab] = ui.index;
                                let next = (((x - 22) / TAB_WIDTH) as usize).min(5);
                                let open = if next == ui.tab {
                                    !ui.browser.open
                                } else {
                                    matches!(next, 2 | 3)
                                };
                                ui.browser.open = false;
                                ui.tab = next;
                                ui.index =
                                    ui.last_page[next].min(v.tabs[next].len().saturating_sub(1));
                                if next == 4 && v.context.starts_with("solo") && ui.index == 0 {
                                    ui.index = meta::select(&v.tabs[4], 0, 160);
                                }
                                if next != 4 && open && v.tabs[next].len() > 1 {
                                    ui.browser.toggle(next, ui.index, &v.tabs[next]);
                                }
                                ui.settings.folded = false
                            } else if !left && x >= 340 {
                                // Hiding keeps the recording. Exit is in the menu.
                                if supervised {
                                    tray::control();
                                } else {
                                    hidden = true;
                                }
                            } else if !left && x >= 300 {
                                ui.settings.compact = !ui.settings.compact
                            } else if !left
                                && (205..296).contains(&x)
                                && v.context.is_empty()
                                && v.story.is_some()
                            {
                                // A Control Centre that is already open reads this too.
                                let _ = fs::write(root.join(centre::DOOR), "replay");
                                let _ = launch("centre");
                            } else if !left
                                && (170..205).contains(&x)
                                && ui.flagged.is_some()
                                && ui.align.is_none()
                            {
                                ui.flag(&v);
                            } else if !left && x >= 205 && ui.align.is_none() {
                                ui.settings.focus = !ui.settings.focus;
                                ui.settings.compact = false;
                            } else {
                                SetCapture(msg.hwnd);
                                drag = Some((left, grip[0], grip[1]))
                            }
                            ui.store(&cfg);
                            dirty = true
                        }
                        WM_MOUSEMOVE => {
                            if let Some((isleft, dx, dy)) = drag {
                                let pos = [msg.pt.x - dx, msg.pt.y - dy];
                                if isleft {
                                    ui.settings.tracker = pos
                                } else {
                                    ui.settings.advisor = pos
                                }
                                dirty = true
                            }
                        }
                        WM_LBUTTONUP => {
                            ReleaseCapture();
                            drag = None;
                            ui.store(&cfg)
                        }
                        WM_RBUTTONUP => {
                            let was = ui.manual;
                            ui.options(msg.hwnd, msg.pt, &cat);
                            if was != ui.manual {
                                let _ = send.send(ui.manual);
                            }
                            ui.store(&cfg);
                            dirty = true
                        }
                        WM_MOUSEWHEEL => {
                            let delta = if (msg.wParam >> 16) as i16 > 0 { -1 } else { 1 };
                            if let Some(i) = ui.align {
                                let k = if msg.wParam & 4 != 0 {
                                    2
                                } else if msg.wParam & 8 != 0 {
                                    0
                                } else {
                                    1
                                };
                                let t = &mut ui.settings.row_mut(i)[k];
                                *t = (*t + delta * 4).clamp(40, 960);
                                ui.store(&cfg)
                            } else if left && ui.browser.open {
                                ui.browser.step(delta);
                            } else if !left {
                                ui.advice_scroll.offset += delta * 90;
                            } else if ui.panel_scroll.limit > 0 && !ui.settings.folded {
                                ui.panel_scroll.offset += delta * 90;
                            } else {
                                ui.index = if ui.tab == 4 {
                                    meta::select(
                                        &v.tabs[4],
                                        ui.index,
                                        if delta > 0 { 0 } else { 345 },
                                    )
                                } else {
                                    (ui.index as i32 + delta).rem_euclid(n as i32) as usize
                                }
                            }
                            dirty = true
                        }
                        _ => {}
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !ui.images.collect().is_empty() {
                dirty = true;
                ui.preview.hide();
                ui.scout_panel.hide();
            }
            if last_art.elapsed() > Duration::from_secs(90) {
                last_art = Instant::now();
                ui.images.cache.clear();
                dirty = true;
            }
            if last_check.elapsed() > Duration::from_millis(750) && drag.is_none() {
                last_check = Instant::now();
                dirty |= ui.flags.refresh();
                let pin = load_pin(root, &cat);
                if pin != ui.pin && !rehearsal {
                    ui.pin = pin;
                    ui.refresh_pin(&v, &cat);
                    dirty = true;
                }
                let stamp = fs::metadata(&cfg).and_then(|m| m.modified()).ok();
                if stamp != settings_time
                    && stamp.is_some()
                    && fs::read(&cfg).is_ok_and(|b| serde_json::from_slice::<Settings>(&b).is_ok())
                {
                    settings_time = stamp;
                    ui.settings = Settings::load(&cfg);
                    dirty = true;
                }
            }
            for (game, mut next) in rx.try_iter() {
                if game_no != game {
                    ui.guide = None;
                    ui.last_shop = None;
                    ui.browser.open = false;
                    ui.last = None;
                    game_no = game;
                    if ui.manual.take().is_some() {
                        let _ = send.send(None);
                    }
                }
                for (i, tab) in library.iter().enumerate() {
                    if !tab.is_empty() {
                        next.tabs[i].extend_from_slice(tab)
                    }
                }
                if ui.settings.hide_solo.unwrap_or(duos_only) && !next.context.starts_with("solo") {
                    meta::hide_solo(&mut next.tabs[4]);
                    if ui.tab == 4 {
                        ui.index = ui.index.min(next.tabs[4].len().saturating_sub(1));
                    }
                    ui.last_page[4] = ui.last_page[4].min(next.tabs[4].len().saturating_sub(1));
                }
                // The live guide is inserted during recruitment. Keep a browsed
                // library page stable when that extra page appears or disappears.
                if let Some(name) = v.tabs[3]
                    .get(if ui.tab == 3 {
                        ui.index
                    } else {
                        ui.last_page[3]
                    })
                    .map(|p| &p.title)
                    && let Some(i) = next.tabs[3].iter().position(|p| p.title == *name)
                {
                    ui.last_page[3] = i;
                    if ui.tab == 3 {
                        ui.index = i;
                    }
                }
                if next.picking && !v.picking {
                    ui.browser.open = false;
                    ui.previous_tab = ui.tab;
                    ui.last_page[ui.tab] = ui.index;
                    ui.tab = 1;
                    ui.index = 0
                }
                if v.picking && !next.picking && ui.tab == 1 {
                    ui.tab = ui.previous_tab;
                    ui.index = ui.last_page[ui.tab]
                }
                if next.context.is_empty() && ui.tab == 0 {
                    ui.tab = 5;
                    ui.index = 0
                }
                if !next.context.is_empty() && v.context.is_empty() && ui.tab == 5 {
                    ui.tab = 0;
                    ui.index = 0
                }
                v = next;
                ui.refresh_pin(&v, &cat);
                dirty = true;
            }
            if stand_in.as_ref().is_some_and(|s| s.ended()) {
                break;
            }
            let game = match &stand_in {
                Some(s) => s.window(),
                None => FindWindowW(null(), wide("Hearthstone").as_ptr()),
            };
            let front = !game.is_null() && GetForegroundWindow() == game;
            hotkeys.set(front && ui.settings.hotkeys);
            let show = !paused
                && !hidden
                && if game.is_null() {
                    !supervised
                } else {
                    IsWindowVisible(game) != 0
                        && IsIconic(game) == 0
                        && (ui.settings.keep_visible || {
                            let active = GetForegroundWindow();
                            let mut pid = 0;
                            GetWindowThreadProcessId(active, &mut pid);
                            active == game || pid == GetCurrentProcessId()
                        })
                };
            if visible != show {
                visible = show;
                if !show {
                    ui.hide();
                    busy = false;
                }
                dirty = true
            }
            if show {
                let rect = (stand_in.as_ref()).map_or_else(|| bounds(game), |s| s.bounds());
                let r = [rect.left, rect.top, rect.right, rect.bottom];
                if r != old_rect {
                    dirty = true;
                    old_rect = r
                }
                wanted.store(ui.settings.second, Ordering::Relaxed);
                let now = guides::now();
                let speaks = ui.settings.assist.speaks(&v.clock, now);
                if speaks != ui.speaks {
                    ui.speaks = speaks;
                    dirty = true;
                }
                if ui
                    .notice
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(2200))
                {
                    ui.notice = None;
                    dirty = true;
                }
                if dirty {
                    ui.paint(&v, &rect, !game.is_null());
                    dirty = false
                }
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ui.tooltip(&rect, pt, &cat, &v);
                // A held button means a card is being dragged, not looked at.
                let free = front && GetAsyncKeyState(VK_LBUTTON as i32) >= 0;
                busy = ui.layer(&v, &rect, &cat, now, free.then_some(pt), !game.is_null());
            }
            if drag.is_some() || busy {
                thread::sleep(Duration::from_millis(12));
            } else {
                // Continue at once when there is new advice or a click.
                MsgWaitForMultipleObjects(0, null(), 0, 40, QS_ALLINPUT);
            }
        }

        CloseHandle(lock);
        Ok(())
    }
}

/// One picture of the whole screen for every state a player can meet.
unsafe fn scenes(ui: &mut Ui, cat: &Catalog, v: &View, rect: &RECT, folder: &Path) -> Result<()> {
    use mechabob::{
        cues,
        moment::{Clock, Loose, loose_ends},
        planner::Action,
        story::{Beat, Story},
        table::{BOARD, SHOP, Spot, Table},
    };
    let s = v.build_state.as_deref().context("No shop")?.clone();
    let now = 72_000.;
    // Invented opponents: real ones belong to someone's game.
    let heroes = ["TB_BaconShop_HERO_56", "TB_BaconShop_HERO_15"];
    // Ask for all art first and give it time to arrive.
    let cards = s.board.iter().chain(&s.shop).chain(&s.hand);
    for id in cards.map(|c| c.card_id.as_str()).chain(heroes) {
        ui.images.read(id, 62, 88);
    }
    let start = Instant::now();
    while !ui.images.pending.is_empty() && start.elapsed() < Duration::from_secs(12) {
        thread::sleep(Duration::from_millis(50));
        ui.images.collect();
    }
    let mut shoot = |name: &str, v: &View, s: &mechabob::model::State, speaks, at: Option<Spot>| {
        ui.speaks = speaks;
        ui.settings.motion = false;
        ui.refresh_pin(v, cat);
        let flag = Flag::of(v, "").filter(|_| name == "flagged");
        ui.flags.flags = flag.into_iter().collect();
        ui.paint(v, rect, true);
        let pointer = at.map(|spot| {
            let t = Table {
                w: (rect.right - rect.left) as f64,
                h: (rect.bottom - rect.top) as f64,
                rows: &ui.settings.rows,
            };
            let (x, y) = t.at(spot);
            POINT {
                x: rect.left + x as i32,
                y: rect.top + y as i32,
            }
        });
        for _ in 0..2 {
            ui.layer(v, rect, cat, now, pointer, true);
            ui.guides.rested();
        }
        ui.layer(v, rect, cat, now, pointer, true);
        stage::save(
            &folder.join(format!("Scene {name}.png")),
            rect,
            Some(s),
            &mut ui.images,
        );
        ui.guides.clear();
    };
    let step = |kind: &'static str, id: i32, target: i32| Action {
        kind,
        target_entity_id: id,
        effect_target_entity_id: target,
        ..Default::default()
    };
    shoot("move", v, &s, true, None);
    shoot("flagged", v, &s, true, None);
    shoot("quiet", v, &s, false, None);
    let mut ahead = v.clone();
    ahead.second = Some(Second::Same);
    shoot("second agrees", &ahead, &s, true, None);
    if let Some(c) = s.shop.last() {
        let action = Action {
            text: format!("Buy {}", c.name),
            ..step("BUY", c.entity_id, 0)
        };
        ahead.second = Some(Second::Other {
            action: Box::new(action),
            art: c.card_id.clone(),
            gain: Some(14),
        });
        shoot("second", &ahead, &s, true, None);
    }
    let mut noted = v.clone();
    noted.reminders = vec!["Upgrade before looking for a pair".into()];
    shoot("note", &noted, &s, false, None);
    let mut late = v.clone();
    late.clock = Clock::preview(now, 14.);
    shoot("last call", &late, &s, true, None);
    late.loose = vec![];
    late.cues = vec![];
    late.badges.clear();
    late.plan = vec![step("END_TURN", 0, 0)];
    late.advice.name = "End turn".into();
    late.odds = Some([58, 6, 36]);
    late.matchup = "Estimate from the last boards you saw".into();
    let shop = s.shop.iter().filter(|c| c.minion()).cloned();
    let boards = [s.board.iter().take(6).cloned().collect(), shop.collect()];
    late.rivals = heroes
        .iter()
        .zip(boards)
        .enumerate()
        .map(|(i, (id, board)): (usize, (_, Vec<_>))| {
            let seen: i32 = board.iter().map(|c| c.attack + c.health).sum();
            mechabob::view::Rival {
                partner: i == 1,
                hero: cat
                    .cards
                    .values()
                    .find(|d| d.card_id == *id)
                    .map_or_else(|| "Rival".into(), |d| d.name.clone()),
                card_id: (*id).into(),
                tier: 5 - i as i32,
                hp: [24, 9][i],
                tribe: mechabob::view::composition(&board),
                board,
                age: Some([1, 3][i]),
                likely: Some(i64::from(seen) * [6, 9][i] / 5),
            }
        })
        .collect();
    shoot("ready", &late, &s, true, None);
    for zone in [SHOP, BOARD] {
        if let Some(a) = v
            .answers
            .iter()
            .filter(|a| a.zone == zone)
            .max_by_key(|a| a.facts.len())
        {
            let at = Spot::Card {
                zone,
                slot: a.slot,
                count: a.count,
            };
            let name = if zone == SHOP {
                "ask shop"
            } else {
                "ask board"
            };
            shoot(name, v, &s, true, Some(at));
        }
    }
    // Moves this shop may not call for, drawn on the same cards.
    let hand = s.hand.iter().find(|c| c.minion()).map(|c| c.entity_id);
    let board = s.board.iter().map(|c| c.entity_id).collect::<Vec<_>>();
    let shop = s.shop.iter().map(|c| c.entity_id).collect::<Vec<_>>();
    let mut plans = vec![(
        "sell",
        vec![
            step("SELL", board[0], 0),
            step("BUY", shop[0], 0),
            step("ROLL", 0, 0),
        ],
    )];
    if let Some(id) = hand {
        plans.push((
            "play",
            vec![step("PLAY", id, board[0]), step("LEVEL", 0, 0)],
        ));
    }
    plans.push((
        "upgrade",
        vec![
            step("LEVEL", 0, 0),
            step("ROLL", 0, 0),
            step("FREEZE", 0, 0),
        ],
    ));
    let cards: Vec<_> = s.board.iter().chain(&s.shop).chain(&s.hand).collect();
    for (name, mut plan) in plans {
        let mut other = v.clone();
        other.plan_art.clear();
        for step in &mut plan {
            let card = cards.iter().find(|c| c.entity_id == step.target_entity_id);
            let on = card.map_or("", |c| &c.name);
            step.text = match step.kind {
                "LEVEL" => "Upgrade to Tier 5".into(),
                "ROLL" => "Refresh".into(),
                "FREEZE" => "Freeze the shop".into(),
                "SELL" => format!("Sell {on}"),
                "PLAY" => format!("Play {on}"),
                _ => format!("Buy {on}"),
            };
            let art = card.map_or(String::new(), |c| c.card_id.clone());
            other.plan_art.push(art);
        }
        other.advice.name = plan[0].text.clone();
        other.advice.detail = match plan[0].kind {
            "LEVEL" => "5g · You can still buy a minion",
            "SELL" => "Board 1 · Makes room",
            _ => "Hand 1",
        }
        .into();
        other.advice.art = other.plan_art[0].clone();
        other.plan = plan.clone();
        other.cues = cues::cues(&s, &plan, None);
        other.loose = loose_ends(&s, &plan);
        shoot(name, &other, &s, true, None);
    }
    let mut swap = late.clone();
    swap.cues = cues::cues(&s, &late.plan, Some((0, s.board.len() - 1)));
    swap.loose = vec![Loose {
        glyph: mechabob::ink::Glyph::Swap,
        text: "Order".into(),
    }];
    shoot("order", &swap, &s, true, None);
    let mut triple = s.clone();
    let name = triple.shop[1].name.clone();
    for c in triple.board.iter_mut().take(2) {
        c.name = name.clone();
        c.golden = false;
    }
    let mut rare = v.clone();
    rare.build_state = Some(Box::new(triple));
    shoot("rare", &rare, &s, true, None);
    let mut over = View {
        tabs: v.tabs.clone(),
        ..Default::default()
    };
    over.advice.name = "Waiting for the next game".into();
    let wins = [55, 62, 71, 48, 66, 74, 58, 41, 30, 37, 22];
    let won = [1, 1, 1, 0, 1, 1, 1, 0, 0, 1, 0];
    over.story = Some(Story {
        place: 3,
        field: 8,
        hero: s.hero.clone().unwrap_or_default(),
        build: "Dragons".into(),
        turn: 11,
        beats: wins
            .iter()
            .zip(won)
            .enumerate()
            .map(|(i, (w, won))| Beat {
                turn: i as i32 + 1,
                win: Some(*w),
                won: Some(won == 1),
            })
            .collect(),
        turning: Some("It turned on turn 8: 6 of 7 won before, 1 of 4 after".into()),
        at: Some(8),
        lesson: Some("Take the visible triple before refreshing".into()),
    });
    shoot("story", &over, &s, true, None);
    Ok(())
}
/// Draw a real decision off the virtual desktop for a local integration check.
unsafe fn preview(
    ui: &mut Ui,
    cat: &Catalog,
    path: &Path,
    folder: &Path,
    cache: &Path,
) -> Result<()> {
    fs::create_dir_all(folder)?;
    let mut p = Parser::default();
    let hand_count = env::var("BOBAI_PREVIEW_HAND")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());
    let focus_turn = env::var("BOBAI_PREVIEW_TURN")
        .ok()
        .and_then(|v| v.parse::<i32>().ok());
    let pass_preview = env::var_os("BOBAI_PREVIEW_PASS").is_some();
    let opening = env::var_os("BOBAI_PREVIEW_OPENING").is_some();
    let warp = env::var_os("BOBAI_PREVIEW_WARP").is_some();
    let mut options = false;
    let mut was_choice = false;
    for line in BufReader::new(File::open(path)?).split(10) {
        let line = line?;
        let l = String::from_utf8_lossy(&line);
        let listed = l.contains("GameState.DebugPrintOptions()");
        let ready = options && !listed;
        options = listed;
        if warp
            && !l.contains("DebugPrintEntityChoices()")
            && was_choice
            && p.snapshot(cat)
                .is_some_and(|s| s.alternate && s.choices.len() == 5)
        {
            let mut v = view(&p, cat, false, None);
            let x =
                GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) + 100;
            let rect = RECT {
                left: x,
                top: 0,
                right: x + 1920,
                bottom: 1080,
            };
            ui.settings = Settings {
                folded: false,
                ..Default::default()
            };
            ui.paint(&v, &rect, true);
            ensure!(!v.badges.is_empty(), "No Timewarped markers");
            for (b, win) in v.badges.iter().zip(&ui.badges) {
                let mut r = rect;
                GetWindowRect(win.0, &mut r);
                println!(
                    "Offer {} · {} · {} · at {},{}",
                    b.slot,
                    b.label,
                    b.note,
                    r.left - rect.left,
                    r.top
                );
            }
            println!("{} · {}", v.advice.name, v.advice.detail);
            // The Meta tab as a Duos-only player sees it.
            v.tabs[4] = library(cat)[4].clone();
            meta::hide_solo(&mut v.tabs[4]);
            ui.tab = 4;
            ui.paint(&v, &rect, true);
            return Ok(());
        }
        was_choice = l.contains("DebugPrintEntityChoices()");
        if (l.contains("GameState.SendOption()") || (focus_turn.is_some() && ready))
            && !warp
            && p.snapshot(cat).is_some_and(|s| {
                s.phase == "recruit"
                    && focus_turn.map_or(
                        opening && s.turn == 1 || pass_preview || s.turn >= 7 && s.shop.len() >= 5,
                        |turn| {
                            s.turn == turn
                                && s.gold == 0
                                && hand_count.is_none_or(|n| s.hand.len() == n)
                        },
                    )
            })
        {
            let mut v = view(&p, cat, false, None);
            if focus_turn.is_none()
                && ((pass_preview && v.passes.is_empty())
                    || (!pass_preview && v.advice.art.is_empty()))
            {
                continue;
            }
            let x =
                GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) + 100;
            let width = env::var("BOBAI_PREVIEW_WIDTH")
                .ok()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(1920)
                .clamp(1280, 3840);
            let rect = RECT {
                left: x,
                top: 0,
                right: x + width,
                bottom: width * 9 / 16,
            };
            ui.settings = Settings {
                folded: false,
                ..Default::default()
            };
            if env::var_os("BOBAI_PREVIEW_SCENES").is_some() {
                ui.settings.folded = true;
                return scenes(ui, cat, &v, &rect, folder);
            }
            if env::var_os("BOBAI_PREVIEW_LOBBY").is_some() {
                ui.tab = 0;
                ui.paint(&v, &rect, true);
                if ui.panel_scroll.limit > 0 {
                    ui.panel_scroll.offset = ui.panel_scroll.limit;
                    ui.paint(&v, &rect, true);
                }
                let (anchor,_) = ui.scout_hits.iter()
                    .filter(|(hit,i)| hit.bottom>hit.top && matches!(&v.tabs[0][0].rows[*i].display,TrackerRow::Standing{role,..} if role!="Ally"))
                    .max_by_key(|(_,i)| match &v.tabs[0][0].rows[*i].display {
                        TrackerRow::Standing{scout:Some(b),..}=>b.board.len(),
                        _=>0
                    }).context("No scouted rival")?;
                let pt = POINT {
                    x: anchor.left + 10,
                    y: (anchor.top + anchor.bottom) / 2,
                };
                ui.tooltip(&rect, pt, cat, &v);
                ui.since = Instant::now() - Duration::from_secs(1);
                ui.tooltip(&rect, pt, cat, &v);
                ensure!(
                    IsWindowVisible(ui.scout_panel.0) != 0 && ui.hover.starts_with("board/"),
                    "No board preview"
                );
                let mut popup = rect;
                ensure!(
                    GetWindowRect(ui.scout_panel.0, &mut popup) != 0
                        && popup.left >= rect.left
                        && popup.right <= rect.right
                        && popup.top >= rect.top
                        && popup.bottom <= rect.bottom,
                    "Board outside the game"
                );
                let (hit, id) = ui.scout_cards.first().context("Missing card hit")?.clone();
                let pos = POINT {
                    x: hit.left + 12,
                    y: hit.top + 12,
                };
                ui.tooltip(&rect, pos, cat, &v);
                ui.since = Instant::now() - Duration::from_secs(1);
                ui.tooltip(&rect, pos, cat, &v);
                ensure!(
                    ui.hover == id && IsWindowVisible(ui.preview.0) != 0,
                    "Cannot inspect scouted card"
                );
                return Ok(());
            }
            if env::var_os("BOBAI_PREVIEW_PIN").is_some() {
                for (i, tab) in library(cat).iter().enumerate() {
                    v.tabs[i].extend_from_slice(tab);
                }
                let b = cat
                    .builds
                    .iter()
                    .find(|b| !b.engines.is_empty() && !b.support.is_empty())
                    .context("Missing build")?;
                ui.tab = 3;
                ui.index = v.tabs[3]
                    .iter()
                    .position(|p| p.title == b.name)
                    .context("Missing build page")?;
                let s = v.build_state.as_mut().context("No shop")?;

                for (i, name) in [&b.engines[0], &b.support[0]].into_iter().enumerate() {
                    s.shop[i].name = name.clone();
                    s.shop[i].card_type = "MINION".into();
                }
                s.gold = 7;
                let mut copy = s.shop[0].clone();
                copy.entity_id = 1000001;
                copy.zone_position = 1;
                copy.golden = false;
                s.board = vec![copy.clone()];
                copy.entity_id += 1;
                s.hand = vec![copy];
                v.badges = vec![Badge {
                    zone: 0,
                    slot: 1,
                    count: s.shop.len(),
                    label: "BUY · TRIPLE".into(),
                    ..Default::default()
                }];
                ui.toggle_pin(&v, cat, folder)?;
                ensure!(
                    load_pin(folder, cat) == Some(b.name.clone()),
                    "Pin did not persist"
                );
                ui.paint(&v, &rect, true);
                for part in ["BobAI Tracker", "Panel", "Live build", "Card marker"] {
                    fs::copy(
                        folder.join(format!("{part}.png")),
                        folder.join(format!("Pinned {part}.png")),
                    )?;
                }
                ui.pin_badges.as_mut().unwrap().retain(|m| m.slot == 1);
                ui.paint(&v, &rect, true);
                fs::copy(folder.join("Card marker.png"), folder.join("Key.png"))?;
                for (file, label, role, focus, grade, limit) in [
                    ("KeyOnly", "", Some(BuildRole::Key), true, None, 130),
                    ("Buy", "BUY", None, true, None, 130),
                    ("Dual", "BUY", Some(BuildRole::Support), true, None, 130),
                    ("Narrow", "BUY", Some(BuildRole::Support), true, None, 85),
                    ("Pick", "PICK", Some(BuildRole::Key), false, None, 180),
                    (
                        "Detail",
                        "BUY · PAIR",
                        Some(BuildRole::Key),
                        false,
                        Some('S'),
                        130,
                    ),
                    ("Pass", "BUY → PASS", Some(BuildRole::Key), true, None, 90),
                    (
                        "Duos",
                        "BUY → PASS",
                        Some(BuildRole::Support),
                        false,
                        Some('A'),
                        90,
                    ),
                ] {
                    let mut sample = Surface::marker(limit);
                    let lines = if grade.is_some() {
                        vec![
                            ("Now 4/6 S".to_string(), LIGHT),
                            ("Later Ally core".to_string(), HUD_LILAC),
                        ]
                    } else {
                        vec![]
                    };
                    let height = sample.card_marker(
                        label,
                        SPARK,
                        (!focus).then_some(2),
                        grade,
                        role,
                        &lines,
                    );
                    ensure!(sample.width <= limit && height <= 160, "Oversized marker");
                    if matches!(file, "Buy" | "Narrow" | "Dual" | "Pick" | "KeyOnly") {
                        ensure!(height == 30, "Expected a single row for {file}");
                    }
                    ui.badges[0].show(&sample, rect.left, rect.top, height);
                    fs::copy(
                        folder.join("Card marker.png"),
                        folder.join(format!("{file}.png")),
                    )?;
                }
                let state = v.build_state.as_deref().unwrap();
                for build in &cat.builds {
                    let page = pinned_guide(state, cat, build);
                    let n = build.engines.len() + build.support.len();
                    for space in [110, 220, 395] {
                        let surface = Surface::new(378, 400);
                        let (height, hits) =
                            surface.guide(&page, &mut ui.images, true, false, true, space);
                        ensure!(
                            height <= space
                                && hits.len() == n
                                && hits
                                    .iter()
                                    .all(|(r, _)| r.bottom <= height && r.right <= 378),
                            "Build layout failed for {} at {space}",
                            build.name
                        );
                        if n == 8 && space == 395 {
                            ui.pinned.show(&surface, rect.left, rect.top, height);
                            fs::copy(
                                folder.join("Live build.png"),
                                folder.join(format!("Roster-{n}.png")),
                            )?;
                        }
                    }
                }
                ui.browser.toggle(3, ui.index, &v.tabs[3]);
                ui.paint(&v, &rect, true);
                ui.toggle_pin(&v, cat, folder)?;
                ensure!(
                    load_pin(folder, cat).is_none() && ui.pin_guide.is_none(),
                    "Unpin failed"
                );
                return Ok(());
            }
            if focus_turn.is_some() {
                ui.paint(&v, &rect, true);
                let parts = ["Counters", "BobAI Rust", "Advice", "Live build"]
                    .map(|name| image::open(folder.join(format!("{name}.png"))))
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()?;
                let mut panel =
                    image::RgbaImage::new(378, parts.iter().map(|p| p.height()).sum::<u32>() + 12);
                let mut y = 0;
                for (i, part) in parts.iter().enumerate() {
                    image::imageops::replace(&mut panel, part, 0, y);
                    y += part.height() as i64 + if i == 0 || i == 2 { 6 } else { 0 };
                }
                panel.save(folder.join("Right.png"))?;
                return Ok(());
            }
            for (i, tab) in library(cat).iter().enumerate() {
                v.tabs[i].extend_from_slice(tab);
            }
            for (tab, name) in [(2, "CardPicker"), (3, "BuildPicker")] {
                ui.tab = tab;
                ui.browser.toggle(tab, 0, &v.tabs[tab]);
                ui.paint(&v, &rect, true);
                fs::copy(
                    folder.join("BobAI Tracker.png"),
                    folder.join(format!("{name}.png")),
                )?;
                if tab == 2 {
                    ensure!(
                        ui.browser.click(58, TRACK_HEAD + 10).is_none(),
                        "tier navigation"
                    );
                    ui.paint(&v, &rect, true);
                    let choice = ui
                        .browser
                        .click(32, TRACK_HEAD + 60)
                        .context("empty tier")?;
                    ensure!(
                        v.tabs[tab][choice].title.starts_with("Tier 2 "),
                        "wrong card group"
                    );
                } else {
                    ensure!(
                        ui.browser.click(212, TRACK_HEAD + 18) == Some(1),
                        "wrong build tile"
                    );
                }
                if tab == 2 {
                    ui.paint(&v, &rect, true);
                    fs::copy(folder.join("Panel.png"), folder.join("Gallery.png"))?;
                }
            }
            let saved = run_pages(&mechabob::history::History::open(cache)?.recent()?, cat);
            if saved.len() >= 2 {
                if p.results.is_empty() {
                    v.tabs[5].clear();
                }
                v.tabs[5].splice(0..0, saved);
                ui.tab = 5;
                ui.index = 0;
                ui.paint(&v, &rect, true);
                fs::copy(folder.join("Panel.png"), folder.join("Runs.png"))?;
                fs::copy(
                    folder.join("BobAI Tracker.png"),
                    folder.join("RunsHeader.png"),
                )?;
                ui.browser.toggle(5, 0, &v.tabs[5]);
                ui.paint(&v, &rect, true);
                fs::copy(
                    folder.join("BobAI Tracker.png"),
                    folder.join("RunsMenu.png"),
                )?;
                ensure!(
                    ui.browser.click(218, TRACK_HEAD + 65) == Some(1),
                    "history browser selection"
                );
                ui.index = 1;
                ui.paint(&v, &rect, true);
                fs::copy(folder.join("Panel.png"), folder.join("History.png"))?;
                ui.index = 0;
            }
            ui.tab = 4;
            for (x, name) in [(58, "MetaDuos"), (160, "MetaSolo"), (250, "MetaTribes")] {
                ui.index = meta::select(&v.tabs[4], 0, x);
                ui.paint(&v, &rect, true);
                fs::copy(folder.join("Panel.png"), folder.join(format!("{name}.png")))?;
                fs::copy(
                    folder.join("BobAI Tracker.png"),
                    folder.join(format!("{name}Header.png")),
                )?;
            }
            ui.index = 0;
            ui.tab = 0;
            ui.paint(&v, &rect, true);
            fs::copy(folder.join("Live build.png"), folder.join("Pinned.png"))?;
            fs::copy(folder.join("Panel.png"), folder.join("Lobby.png"))?;
            ui.tab = 3;
            ui.paint(&v, &rect, true);
            fs::copy(folder.join("Panel.png"), folder.join("Builds.png"))?;
            fs::copy(
                folder.join("BobAI Tracker.png"),
                folder.join("BuildsHeader.png"),
            )?;
            ui.tab = 1;
            if pass_preview {
                ui.index = v.tabs[1]
                    .iter()
                    .position(|p| p.title.starts_with("Keep or pass"))
                    .context("Missing keep-or-pass page")?;
            }
            ui.paint(&v, &rect, true);
            if pass_preview {
                fs::copy(folder.join("Panel.png"), folder.join("KeepOrPass.png"))?;
            }
            for win in [&ui.advisor, &ui.tracker, &ui.counter]
                .into_iter()
                .chain(ui.badges.iter())
            {
                let style = GetWindowLongW(win.0, GWL_EXSTYLE) as u32;
                ensure!(
                    style & WS_EX_TRANSPARENT != 0
                        && style & WS_EX_NOACTIVATE != 0
                        && IsWindowVisible(win.0) != 0,
                    "Missing click-through window"
                )
            }
            ensure!(
                GetWindowLongW(ui.left.0, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0,
                "Header must be interactive"
            );
            println!(
                "Rendered {} click-through badges, {} artwork items",
                ui.badges.len(),
                ui.images.cache.values().filter(|x| x.is_some()).count()
            );
            for (header, body, out) in [
                ("BobAI Rust", "Advice", "Focus"),
                ("BobAI Tracker", "Panel", "Tracker"),
                ("BuildsHeader", "Builds", "BuildGuide"),
                ("RunsHeader", "Runs", "RunOverview"),
                ("MetaDuosHeader", "MetaDuos", "Meta"),
                ("MetaTribesHeader", "MetaTribes", "Tribes"),
            ] {
                if out == "RunOverview" && v.tabs[5].len() < 2 {
                    continue;
                }
                let a = image::open(folder.join(format!("{header}.png")))?;
                let b = image::open(folder.join(format!("{body}.png")))?;
                let mut preview = image::RgbaImage::new(a.width(), a.height() + b.height());
                image::imageops::replace(&mut preview, &a, 0, 0);
                image::imageops::replace(&mut preview, &b, 0, a.height().into());
                preview.save(folder.join(format!("{out}.png")))?;
            }
            if !ui.badges.is_empty() && IsWindowVisible(ui.badges[0].0) != 0 {
                fs::copy(
                    folder.join("Card marker.png"),
                    folder.join("FocusBadge.png"),
                )?;
            }
            if let Some((turn, team)) = p.teams.last_key_value()
                && mechabob::combat::team_blocker(team.each_ref(), true).is_none()
            {
                let mut fight = View {
                    in_combat: true,
                    ..Default::default()
                };
                let opener = mechabob::log::Wave {
                    ours: p
                        .history
                        .iter()
                        .any(|w| w.left.turn == *turn && w.left.hero == team[0].hero),
                    left: team[0].clone(),
                    right: team[2].clone(),
                };
                fight.duos_combat(
                    &mechabob::model::State {
                        turn: *turn,
                        ..Default::default()
                    },
                    cat,
                    Some(&opener),
                    Some(team),
                    p.second_wave(),
                );
                fight.context = v.context.clone();
                ui.paint(&fight, &rect, true);
                for (from, to) in [("BobAI Rust", "CombatHeader"), ("Advice", "Combat")] {
                    fs::copy(
                        folder.join(format!("{from}.png")),
                        folder.join(format!("{to}.png")),
                    )?;
                }
                let head = image::open(folder.join("CombatHeader.png"))?;
                let body = image::open(folder.join("Combat.png"))?;
                let mut combined =
                    image::RgbaImage::new(head.width(), head.height() + body.height());
                image::imageops::replace(&mut combined, &head, 0, 0);
                image::imageops::replace(&mut combined, &body, 0, head.height().into());
                combined.save(folder.join("Fight.png"))?;
                ui.paint(&v, &rect, true);
            }
            ui.settings.focus = false;
            ui.paint(&v, &rect, true);
            fs::copy(folder.join("Advice.png"), folder.join("Details.png"))?;
            if let Ok(id) = env::var("BOBAI_PREVIEW_CARD") {
                ui.hits = vec![(rect, id.clone())];
                ui.hover = id;
                ui.since = Instant::now() - Duration::from_secs(1);
                ui.tooltip(&rect, POINT { x: x + 54, y: 350 }, cat, &v);
            }
            // Synthetic examples keep the grade renderer testable with Duos-only logs.
            for (file, label, note) in [("Grade", "BUY · PAIR", "Fit 4/5"), ("GradeOnly", "", "")]
            {
                v.badges = vec![Badge {
                    zone: 0,
                    slot: 2,
                    count: 3,
                    label: label.into(),
                    note: note.into(),
                    grade: Some('S'),
                    outlook: None,
                    role: None,
                }];
                ui.paint(&v, &rect, true);
                fs::copy(
                    folder.join("Card marker.png"),
                    folder.join(format!("{file}.png")),
                )?;
            }
            v.badges[0].grade = None;
            v.badges[0].label = "BUY → PASS".into();
            v.badges[0].note = "Duos +8pp".into();
            v.badges[0].outlook = Some(mechabob::view::Outlook {
                now: "4/6 S".into(),
                later: "Ally core".into(),
                reason: String::new(),
            });
            ui.paint(&v, &rect, true);
            fs::copy(folder.join("Card marker.png"), folder.join("Outlook.png"))?;
            ui.settings.outlook = false;
            v.badges[0].label.clear();
            v.badges[0].note.clear();
            v.badges[0].grade = Some('S');
            ui.settings.grades = false;
            ui.paint(&v, &rect, true);
            ensure!(
                IsWindowVisible(ui.badges[0].0) == 0,
                "Grade toggle left a marker behind"
            );
            ui.hide();
            return Ok(());
        }
        p.feed(&l, cat)
    }
    anyhow::bail!("No suitable shop decision in replay")
}
