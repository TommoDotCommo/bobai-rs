//! The frame around every page: header, menu, quick search, messages and shortcuts.
use super::*;
use egui::{Align, Align2, FontId, Key, Layout, Modifiers, Sense, Stroke, pos2};
use mechabob::find;

pub(super) const HOME: usize = 0;
pub(super) const LIVE: usize = 1;
pub(super) const REPLAY: usize = 2;
pub(super) const CARDS: usize = 3;
pub(super) const BUILDS: usize = 4;
pub(super) const OVERLAY: usize = 5;
pub(super) const DATA: usize = 6;
pub(super) const CHECKS: usize = 7;
pub(super) const SIMULATOR: usize = 8;
pub(super) const LINK: usize = 9;
pub(super) const NOTES: usize = 10;
pub(super) const DRILLS: usize = 11;
pub(super) const TABLE: usize = 12;
pub(super) const FLAGS: usize = 13;
/// Page numbers are fixed. The menu lists them in this order.
pub(super) const ORDER: [usize; 13] = [
    HOME, LIVE, REPLAY, FLAGS, DRILLS, TABLE, SIMULATOR, CARDS, BUILDS, NOTES, OVERLAY, LINK, DATA,
];
pub(super) const MENU: [&str; 14] = [
    "Home",
    "Live game",
    "Replay",
    "Cards",
    "Builds",
    "Overlay",
    "Data",
    "Data",
    "Simulator",
    "Duos Link",
    "Notes",
    "Drills",
    "Practice table",
    "Flags",
];
const KEYS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Anywhere",
        &[
            ("Ctrl K", "Search cards, builds, matches and pages"),
            ("Ctrl 1–9", "Open a page, in menu order"),
            ("F1  or  ?", "Show this list"),
            ("Esc", "Close a window or card preview"),
        ],
    ),
    (
        "Replay",
        &[
            ("←  →", "Previous or next decision"),
            ("↑  ↓", "Previous or next turn"),
            ("D", "Next disagreement"),
            ("M", "Next mistake"),
        ],
    ),
    (
        "Drills and practice table",
        &[
            ("R  U  F", "Refresh, upgrade or freeze"),
            ("1–7", "Buy or pick that card"),
            ("Enter", "Next question or end turn"),
            ("Space", "Ask MechaBob at the practice table"),
            ("Ctrl Z", "Take back a move at the practice table"),
        ],
    ),
    (
        "In Hearthstone",
        &[
            ("Ctrl Shift A", "Choose when MechaBob speaks up"),
            ("Ctrl Shift B", "Hide or show MechaBob"),
            ("Ctrl Shift F", "Switch Focus and Details"),
            ("Ctrl Shift W", "Flag the advice on screen as wrong"),
            ("Ctrl Shift ←  →", "Change tracker tab"),
        ],
    ),
];
struct Toast {
    text: String,
    until: Instant,
}
#[derive(Clone)]
enum Hit {
    Page(usize),
    Card(String),
    Build(usize),
    Match(usize),
    Job(&'static str),
    Overlay,
    Keys,
    Note,
}
pub(super) struct Shell {
    toasts: Vec<Toast>,
    searching: bool,
    keys: bool,
    query: String,
    pick: usize,
    /// Bring the selected build into view once.
    pub(super) reveal: bool,
    /// The settings file as this window last wrote or read it.
    saved: Vec<u8>,
    checked: Instant,
}
impl Shell {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            toasts: vec![],
            searching: env::var_os("BOBAI_TEST_PALETTE").is_some(),
            keys: env::var_os("BOBAI_TEST_KEYS").is_some(),
            query: env::var("BOBAI_TEST_PALETTE").unwrap_or_default(),
            pick: 0,
            reveal: false,
            saved: serde_json::to_vec(settings).unwrap_or_default(),
            checked: Instant::now(),
        }
    }
    pub(super) fn open(&self) -> bool {
        self.searching || self.keys
    }
}
pub(super) fn job_name(cmd: &str) -> &'static str {
    match cmd {
        "import" => "Importing Hearthstone logs…",
        "refresh" => "Downloading card and build data…",
        "insights" => "Comparing your choices with MechaBob's…",
        "combat-check" => "Checking saved combats…",
        "validate" => "Replaying your recordings…",
        _ => "Working…",
    }
}
/// What the tracker button does, if it can do anything now.
fn tracker_action(status: &str) -> Option<&'static str> {
    match status {
        "Tracker off" => Some("Start tracker"),
        "Tracker error" => Some("Retry tracker"),
        "Tracking" => Some("Hide overlay"),
        "Overlay paused" => Some("Show overlay"),
        _ => None,
    }
}
pub(super) fn menu_width(narrow: bool) -> f32 {
    if narrow { 68. } else { 194. }
}
impl Desk {
    /// Apply changes as they are made, and follow the ones made in the overlay.
    pub(super) fn sync_settings(&mut self, ctx: &egui::Context) {
        let path = self.root.with_file_name("overlay-rust.json");
        let Ok(now) = serde_json::to_vec(&self.settings) else {
            return;
        };
        if now != self.shell.saved {
            // Wait for the end of a drag before writing.
            if !ctx.input(|i| i.pointer.any_down()) {
                if let Err(e) = fs::write(&path, &now) {
                    self.status = format!("Could not save the overlay settings · {e}");
                }
                self.shell.saved = now;
            }
        } else if self.shell.checked.elapsed() > Duration::from_millis(500) {
            self.shell.checked = Instant::now();
            // A half-written file does not parse. Read it again next time.
            if fs::read(&path).is_ok_and(|b| serde_json::from_slice::<Settings>(&b).is_ok()) {
                let disk = Settings::load(&path);
                if let Ok(bytes) = serde_json::to_vec(&disk)
                    && bytes != self.shell.saved
                {
                    self.settings = disk;
                    self.shell.saved = bytes;
                }
            }
        }
    }
    pub(super) fn header(&mut self, ui: &mut Panel, narrow: bool) {
        bar(ui, |ui| {
            ui.set_min_height(38.);
            ui.label(
                Text::new(if self.page == HOME {
                    ""
                } else {
                    MENU[self.page]
                })
                .font(display(if narrow { 24. } else { 29. }))
                .color(CREAM),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if narrow {
                    "Search"
                } else {
                    "Search     Ctrl K"
                };
                if ui
                    .add(egui::Button::new(Text::new(label).color(MUTED)).fill(SURFACE))
                    .on_hover_text("Find a card, build, match or page")
                    .clicked()
                {
                    self.toggle_search();
                }
                if self.page == REPLAY && !self.records.is_empty() {
                    self.match_picker(ui, narrow);
                }
            });
        });
        ui.add_space(6.);
    }
    fn match_picker(&mut self, ui: &mut Panel, narrow: bool) {
        let total = self.records.len();
        let mut next = self.game.min(total - 1);
        // Laid out from the right. Matches are listed newest first.
        if ui
            .add_enabled(next > 0, egui::Button::new("›"))
            .on_hover_text("Newer match")
            .clicked()
        {
            next -= 1;
        }
        egui::ComboBox::from_id_salt("games")
            .width(if narrow { 240. } else { 390. })
            .selected_text(match_title(&self.records[next].0))
            .show_ui(ui, |ui| {
                for (i, (name, _)) in self.records.iter().enumerate() {
                    ui.selectable_value(&mut next, i, match_title(name));
                }
            });
        if ui
            .add_enabled(next + 1 < total, egui::Button::new("‹"))
            .on_hover_text("Older match")
            .clicked()
        {
            next += 1;
        }
        if next != self.game {
            self.game = next;
            self.step = 0;
        }
        let kept = self.log_kept();
        let button = ui.add_enabled(kept, egui::Button::new("Rehearse"));
        if button
            .on_hover_text("Play this game again from this turn, with the overlay on top")
            .on_disabled_hover_text("Hearthstone has removed the log of this game")
            .clicked()
        {
            self.rehearse_match();
        }
    }
    pub(super) fn menu(&mut self, ctx: &egui::Context, narrow: bool) {
        let status = tray::status();
        let action = tracker_action(&status);
        let page = if self.page == CHECKS { DATA } else { self.page };
        egui::SidePanel::left("nav")
            .resizable(false)
            .show_separator_line(false)
            .exact_width(menu_width(narrow))
            .frame(
                egui::Frame::new()
                    // The painting runs on behind the menu.
                    .fill(if self.scenic() {
                        Color::from_rgba_unmultiplied(11, 17, 33, 165)
                    } else {
                        SIDE
                    })
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                let wall = ui.max_rect().expand(14.);
                let p = ui.painter().with_clip_rect(wall);
                if !self.scenic() {
                    planks(&p, wall);
                    p.rect_filled(wall, 0., Color::from_rgba_unmultiplied(10, 16, 32, 205));
                }
                let post = egui::Rect::from_min_max(wall.right_top() - vec2(3., 0.), wall.max);
                sweep(
                    &p,
                    post,
                    Color::from_rgb(232, 172, 82),
                    Color::from_rgb(112, 66, 28),
                );
                egui::TopBottomPanel::bottom("tracker")
                    .frame(egui::Frame::new())
                    .show_separator_line(false)
                    .show_inside(ui, |ui| self.tracker_card(ui, &status, action, narrow));
                // Every page stays in sight, also in a short window.
                let around = if narrow { 50. } else { 66. + 3. * 20. };
                let row = (ui.available_height() - around) / ORDER.len() as f32 - 3.;
                let row = row.clamp(27., 38.);
                egui::ScrollArea::vertical()
                    .id_salt("navigation")
                    .show(ui, |ui| {
                        if narrow {
                            let (r, _) = ui.allocate_exact_size(vec2(40., 46.), Sense::hover());
                            brand_icon(ui, r.center() - vec2(0., 4.), 36.);
                        } else {
                            brand(ui);
                        }
                        ui.spacing_mut().item_spacing.y = 3.;
                        for i in ORDER {
                            // Playing, training, looking things up, setting up.
                            if matches!(i, DRILLS | CARDS | OVERLAY) && !narrow {
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 14.),
                                    Sense::hover(),
                                );
                                ui.painter().line_segment(
                                    [r.left_center() + vec2(6., 0.), r.right_center()],
                                    egui::Stroke::new(1.0_f32, COPPER.gamma_multiply(0.5)),
                                );
                            }
                            if nav(ui, i, MENU[i], i == page, row) {
                                self.page = i;
                            }
                        }
                    });
            });
    }
    fn tracker_card(
        &mut self,
        ui: &mut Panel,
        status: &str,
        action: Option<&'static str>,
        narrow: bool,
    ) {
        let mood = match status {
            "Tracking" => Mood::Ready,
            "Tracker error" => Mood::Sorry,
            "Starting" | "Finishing" => Mood::Think,
            _ => Mood::Asleep,
        };
        ui.add_space(8.);
        if narrow {
            let ring = match action {
                Some("Hide overlay") => AQUA,
                Some(_) => HONEY,
                None => Color::TRANSPARENT,
            };
            let hit = head(ui, mood, 18.)
                .interact(Sense::click())
                .on_hover_text(action.map_or(status.to_owned(), |a| format!("{status} · {a}")));
            let wide = if hit.hovered() { 3. } else { 1.6_f32 };
            ui.painter()
                .circle_stroke(hit.rect.center(), 20.5, Stroke::new(wide, ring));
            if action.is_some()
                && hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                tray::control();
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            head(ui, mood, 16.);
            let text = if status == "Sleeping" {
                "Waiting for a game"
            } else {
                status
            };
            ui.label(Text::new(text).size(14.).color(CREAM))
                .on_hover_text(&self.capture);
        });
        if let Some(action) = action {
            let size = [ui.available_width(), 34.];
            let hit = if action == "Hide overlay" {
                ui.add_sized(size, egui::Button::new(action).fill(LIFT))
            } else {
                ui.add_sized(size, primary(action))
            };
            if hit.clicked() {
                tray::control();
            }
        }
    }
    fn toggle_search(&mut self) {
        let shell = &mut self.shell;
        shell.searching = !shell.searching;
        shell.keys = false;
        shell.query.clear();
        shell.pick = 0;
    }
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.toggle_search();
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (key, page) in digits.into_iter().zip(ORDER) {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                self.page = page;
                self.shell.searching = false;
                self.shell.keys = false;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.shell.keys = !self.shell.keys;
        }
        if self.shell.open()
            || self.pad.open()
            || ctx.wants_keyboard_input()
            || ctx.memory(|m| m.any_popup_open())
        {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Questionmark)) {
            self.shell.keys = true;
        }
        match self.page {
            REPLAY => self.replay_keys(ctx),
            DRILLS => self.drill_keys(ctx),
            TABLE => self.table_keys(ctx),
            _ => {}
        }
    }
    fn hits(&self) -> Vec<(u32, &'static str, String, Hit)> {
        let q = self.shell.query.as_str();
        let mut all = vec![];
        let mut add = |kind, text: String, extra: &str, hit, bias: u32| {
            let score = if q.trim().is_empty() {
                Some(0)
            } else {
                find::rank(q, &text).or_else(|| find::rank(q, extra).map(|s| s + 3))
            };
            if let Some(s) = score {
                all.push((s * 4 + bias, kind, text, hit));
            }
        };
        for i in ORDER {
            let extra = match i {
                REPLAY => "match history games review",
                FLAGS => "wrong advice better move bug report first games checklist",
                SIMULATOR => "combat fight odds board code",
                NOTES => "remember reminder tips",
                DRILLS => "train quiz practice mistakes repeat",
                TABLE => "train play bots offline game sandbox tavern",
                BUILDS => "strategy guide pin composition",
                OVERLAY => "settings size opacity layout hotkeys badges assist sound motion",
                DATA => "import logs refresh update validation accuracy",
                LINK => "partner connect host join",
                _ => "",
            };
            add("Page", MENU[i].into(), extra, Hit::Page(i), 0);
        }
        if let Some(action) = tracker_action(&tray::status()) {
            add(
                "Action",
                action.into(),
                "overlay tracker pause resume",
                Hit::Overlay,
                0,
            );
        }
        for (text, extra, hit) in [
            ("Import logs", "history games power.log", Hit::Job("import")),
            (
                "Refresh card data",
                "download patch update",
                Hit::Job("refresh"),
            ),
            ("New note", "remember reminder write", Hit::Note),
            ("Keyboard shortcuts", "keys help hotkeys", Hit::Keys),
        ] {
            add("Action", text.into(), extra, hit, 1);
        }
        for (i, b) in self.cat.builds.iter().enumerate() {
            add("Build", b.name.clone(), &b.tribe, Hit::Build(i), 1);
        }
        for (i, (name, _)) in self.records.iter().enumerate() {
            add("Match", match_title(name), "", Hit::Match(i), 3);
        }
        // Too many to list before anything is typed.
        if !q.trim().is_empty() {
            for d in self.cat.cards.values().filter(|d| {
                (d.is_pool_minion || d.is_pool_spell || d.card_type == "HERO")
                    && d.normal_db.is_none()
            }) {
                add("Card", d.name.clone(), "", Hit::Card(d.card_id.clone()), 2);
            }
        }
        all.sort_by(|a, b| {
            let order = a.0.cmp(&b.0);
            if q.trim().is_empty() {
                order
            } else {
                order.then_with(|| a.2.len().cmp(&b.2.len()).then_with(|| a.2.cmp(&b.2)))
            }
        });
        all.truncate(40);
        all
    }
    /// Quick search and the shortcut list. Both close with Esc or a click outside.
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        if self.shell.keys {
            let modal = egui::Modal::new(egui::Id::new("shortcuts"))
                .frame(window_frame())
                .show(ctx, |ui| {
                    ui.set_width(430.);
                    heading(ui, "Keyboard shortcuts");
                    for (group, keys) in KEYS {
                        ui.add_space(8.);
                        tag(ui, group);
                        for (name, what) in keys {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(140., 24.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.set_min_width(140.);
                                        key(ui, name);
                                    },
                                );
                                ui.label(*what);
                            });
                        }
                    }
                });
            if modal.should_close() {
                self.shell.keys = false;
            }
        }
        if !self.shell.searching {
            return;
        }
        let hits = self.hits();
        let (down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.key_pressed(Key::Enter),
            )
        });
        let last = hits.len().saturating_sub(1);
        let mut pick = self.shell.pick.min(last);
        if down {
            pick = if pick == last { 0 } else { pick + 1 };
        }
        if up {
            pick = if pick == 0 { last } else { pick - 1 };
        }
        let mut chosen = enter.then_some(pick);
        let modal = egui::Modal::new(egui::Id::new("quick search"))
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.set_width(560_f32.min(ui.ctx().screen_rect().width() - 80.));
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.shell.query)
                        .hint_text("Card, build, match or page")
                        .font(FontId::proportional(20.))
                        .margin(egui::Margin::symmetric(12, 10))
                        .desired_width(f32::INFINITY),
                );
                field.request_focus();
                if field.changed() {
                    pick = 0;
                }
                ui.add_space(4.);
                egui::ScrollArea::vertical()
                    .max_height(400.)
                    .min_scrolled_height(400.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        if hits.is_empty() {
                            ui.add_space(12.);
                            ui.label(Text::new("Nothing matches").color(MUTED));
                        }
                        for (i, (_, kind, text, hit)) in hits.iter().enumerate() {
                            let (r, res) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 44.),
                                Sense::click(),
                            );
                            if (down || up) && i == pick {
                                ui.scroll_to_rect(r, None);
                            }
                            // The pointer takes over only while it moves.
                            if res.hovered() && ui.input(|i| i.pointer.is_moving()) {
                                pick = i;
                            }
                            let p = ui.painter();
                            if i == pick {
                                p.rect_filled(r, 7., LIFT);
                            }
                            // Known by their portraits, the way they are in the game.
                            let face = match hit {
                                Hit::Card(id) => Some(id.as_str()),
                                Hit::Build(i) => (self.cat.builds[*i].engines.iter())
                                    .find_map(|n| minion(&self.cat, n))
                                    .map(|d| d.card_id.as_str()),
                                Hit::Match(i) => (self.records[*i].1.steps.iter())
                                    .find_map(|s| s.state.hero_card_id.as_deref()),
                                _ => None,
                            };
                            if let Some(id) = face {
                                let c = pos2(r.left() + 27., r.center().y);
                                self.art.medal(ui, id, c, vec2(15., 18.), false);
                            } else if let Hit::Page(i) = hit {
                                page_sign(
                                    ui.painter(),
                                    *i,
                                    pos2(r.left() + 27., r.center().y),
                                    MUTED,
                                );
                            }
                            let p = ui.painter();
                            p.text(
                                pos2(r.left() + 54., r.center().y),
                                Align2::LEFT_CENTER,
                                fit(ui, text, FontId::proportional(16.), r.width() - 150.),
                                FontId::proportional(16.),
                                CREAM,
                            );
                            p.text(
                                pos2(r.right() - 12., r.center().y),
                                Align2::RIGHT_CENTER,
                                kind,
                                FontId::proportional(13.5),
                                MUTED,
                            );
                            if let Hit::Card(id) = hit {
                                inspect(&res, id);
                            }
                            if res
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                chosen = Some(i);
                            }
                        }
                    });
            });
        self.shell.pick = pick;
        let close = modal.should_close();
        if let Some((.., hit)) = chosen.and_then(|i| hits.get(i)) {
            let hit = hit.clone();
            self.shell.searching = false;
            self.go(hit);
        } else if close {
            self.shell.searching = false;
        }
    }
    fn go(&mut self, hit: Hit) {
        match hit {
            Hit::Page(i) => self.page = i,
            Hit::Note => self.pad.write(Default::default()),
            Hit::Card(id) => {
                self.page = CARDS;
                self.category = 0;
                self.tier = 0;
                self.tribe.clear();
                self.card = 0;
                self.search = self
                    .cat
                    .cards
                    .get(&id)
                    .map_or_else(String::new, |d| d.name.clone());
            }
            Hit::Build(i) => {
                self.page = BUILDS;
                self.build_filter.clear();
                self.build = i;
                self.shell.reveal = true;
            }
            Hit::Match(i) => self.open_step(i, 0),
            Hit::Job(cmd) => self.job(cmd),
            Hit::Overlay => tray::control(),
            Hit::Keys => self.shell.keys = true,
        }
    }
    /// Short messages in the corner. They never move the page.
    pub(super) fn toasts(&mut self, ctx: &egui::Context) {
        let status = std::mem::take(&mut self.status);
        if !status.trim().is_empty() {
            let wait = Duration::from_millis(4500 + 45 * status.len().min(300) as u64);
            self.shell.toasts.retain(|t| t.text != status);
            self.shell.toasts.push(Toast {
                text: status,
                until: Instant::now() + wait,
            });
        }
        self.shell.toasts.retain(|t| t.until > Instant::now());
        let busy = self.task.as_ref().map(|(name, _)| job_name(name));
        if busy.is_none() && self.shell.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("messages"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20., -20.))
            .show(ctx, |ui| {
                ui.set_max_width(380.);
                if let Some(text) = busy {
                    window_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            working(ui, 18.);
                            ui.label(text);
                        });
                    });
                }
                let mut gone = None;
                for (i, t) in self.shell.toasts.iter().enumerate() {
                    let shown = window_frame().show(ui, |ui| {
                        // Reports can run to many lines.
                        let mut lines = t.text.lines().take(7).collect::<Vec<_>>().join("\n");
                        if t.text.lines().count() > 7 {
                            lines += "\n…";
                        }
                        ui.label(lines);
                    });
                    if shown
                        .response
                        .interact(Sense::click())
                        .on_hover_text("Select to dismiss")
                        .clicked()
                    {
                        gone = Some(i);
                    }
                }
                if let Some(i) = gone {
                    self.shell.toasts.remove(i);
                }
            });
    }
}
pub(super) fn window_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, EDGE_LINE))
        .corner_radius(12)
        .inner_margin(16)
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color::from_black_alpha(150),
        })
}
