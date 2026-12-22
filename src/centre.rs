//! Native control centre. Rendering stays independent of log parsing and network work.
use super::*;
#[path = "progress.rs"]
mod progress;
#[path = "simulator.rs"]
mod simulator;
#[path = "stages.rs"]
mod stages;
#[path = "tavern.rs"]
mod tavern;
#[path = "centre_ui.rs"]
mod widgets;
use bobai::{
    coach::Tape,
    history::{Finish, History},
};
use eframe::egui::{self, Color32 as Color, RichText as Text, Ui as Panel, vec2};
use std::os::windows::process::CommandExt;
use tavern::*;
use widgets::*;
const AQUA: Color = Color::from_rgb(100, 225, 190);
const HONEY: Color = Color::from_rgb(255, 201, 109);
const INK: Color = Color::from_rgb(16, 14, 29);
const SURFACE: Color = Color::from_rgb(32, 28, 49);
/// Page numbers are fixed. ORDER sets how the menu lists them.
const ORDER: [usize; 10] = [0, 1, 2, 8, 3, 4, 5, 9, 6, 7];
const MENU: [&str; 10] = [
    "Overview",
    "Live game",
    "Replay",
    "Cards",
    "Strategy",
    "Overlay",
    "Data & learning",
    "Validation",
    "Simulator",
    "Duos Link",
];
/// Card rows that can be aligned, by overlay zone.
const ROWS: [(usize, &str); 5] = [
    (0, "Shop"),
    (1, "Board"),
    (3, "Offers"),
    (4, "Heroes"),
    (bobai::view::WARP_ZONE, "Timewarp"),
];
fn tag(ui: &mut Panel, s: impl Into<String>) {
    ui.label(Text::new(s).size(14.).color(AQUA).strong());
}
fn heading(ui: &mut Panel, s: impl Into<String>) {
    ui.label(Text::new(s).font(display(21.)).color(CREAM));
}
fn box_ui(ui: &mut Panel, add: impl FnOnce(&mut Panel)) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, EDGE_LINE))
        .corner_radius(13)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
    ui.add_space(8.);
}
struct Art {
    images: Images,
    textures: HashMap<String, Option<egui::TextureHandle>>,
}
impl Art {
    fn texture(&mut self, ctx: &egui::Context, id: &str) -> Option<&egui::TextureHandle> {
        if self.textures.len() > 220 {
            self.textures.clear()
        }
        let tex = self.textures.entry(id.into()).or_insert_with(|| {
            let im = self.images.read(id, 290, 460)?;
            let mut pixels = im.as_raw().clone();
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2)
            }
            Some(ctx.load_texture(
                id,
                egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    &pixels,
                ),
                Default::default(),
            ))
        });
        tex.as_ref()
    }
    fn thumbnail(&mut self, ui: &Panel, id: &str, r: egui::Rect) -> bool {
        let Some(t) = self.texture(ui.ctx(), id) else {
            return false;
        };
        let scale = (r.width() / t.size_vec2().x).min(r.height() / t.size_vec2().y);
        let dest = egui::Rect::from_center_size(r.center(), t.size_vec2() * scale);
        egui::Image::new(t).paint_at(ui, dest);
        true
    }
    fn draw(&mut self, ui: &mut Panel, id: &str, size: f32) {
        if let Some(t) = self.texture(ui.ctx(), id) {
            let image = ui.add(
                egui::Image::new(t).fit_to_exact_size(t.size_vec2() * (size / t.size_vec2().x)),
            );
            inspect(&image, id);
        }
    }
    fn cards(&mut self, ui: &mut Panel, title: &str, cards: &[Card]) {
        if cards.is_empty() {
            return;
        }
        styled(ui, title, 15., AQUA);
        // Measure buffed stats before splitting a board into rows. Both chips must fit.
        let number_width = |n: i32| {
            ui.painter()
                .layout_no_wrap(n.to_string(), egui::FontId::proportional(15.), CREAM)
                .size()
                .x
        };
        let minimum = cards
            .iter()
            .filter(|c| c.minion())
            .map(|c| 78. + number_width(c.attack) + number_width(c.health))
            .fold(122_f32, f32::max);
        let cols = ((ui.available_width() + 6.) / (minimum + 6.))
            .floor()
            .clamp(1., 7.) as usize;
        let width = ((ui.available_width() + 6.) / cols as f32 - 6.)
            .floor()
            .min(minimum.max(158.));

        for cards in cards.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for c in cards {
                    let row = egui::Frame::new()
                        .fill(SURFACE)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if c.golden { HONEY } else { EDGE_LINE },
                        ))
                        .inner_margin(7)
                        .corner_radius(9)
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(width - 16.);
                                ui.spacing_mut().item_spacing.y = 4.;
                                if self.texture(ui.ctx(), &c.card_id).is_some() {
                                    let (r, _) = ui.allocate_exact_size(
                                        vec2(width - 16., 134.),
                                        egui::Sense::hover(),
                                    );
                                    self.thumbnail(ui, &c.card_id, r);
                                }
                                if c.tier > 0 {
                                    ui.horizontal(|ui| {
                                        chip(ui, "Tier", format!("Tier {}", c.tier));
                                    });
                                }
                                ui.allocate_ui(vec2(width - 16., 40.), |ui| {
                                    ui.set_min_height(40.);
                                    ui.label(Text::new(&c.name).color(BLUE).size(15.).strong());
                                });
                                if let Some(reason) = c.restriction() {
                                    ui.label(Text::new(reason.label()).strong().color(HONEY));
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.;
                                    if c.minion() {
                                        chip(ui, "ATK", c.attack);
                                        chip(ui, "HP", c.health);
                                    } else if c.card_type == "HERO" {
                                        chip(ui, "Hero", "Hero");
                                    } else if c.cost > 0 || c.card_type == "SPELL" {
                                        chip(ui, "Cost", c.cost);
                                    }
                                });
                                let keywords = [
                                    (c.golden, "Golden"),
                                    (c.taunt, "Taunt"),
                                    (c.divine_shield, "Shield"),
                                    (c.reborn, "Reborn"),
                                    (c.venomous, "Venomous"),
                                    (c.poisonous, "Poisonous"),
                                    (c.windfury, "Windfury"),
                                ]
                                .into_iter()
                                .filter_map(|(on, name)| on.then_some(name))
                                .collect::<Vec<_>>();
                                if !keywords.is_empty() {
                                    ui.label(
                                        Text::new(keywords.join(" · ")).size(13.).color(HONEY),
                                    );
                                }
                            });
                        });
                    inspect(&row.response, &c.card_id);
                }
            });
        }
        ui.add_space(10.);
    }
}
#[derive(Default)]
struct Lab {
    key: Option<(usize, i32)>,
    side: usize,
    from: usize,
    to: usize,
    result: Option<[[i32; 3]; 2]>,
}
impl Lab {
    fn load_move(&mut self, game: usize, r: &bobai::coach::PositionReview) {
        *self = Self {
            key: Some((game, r.turn)),
            side: r.side,
            from: r.from,
            to: r.to,
            result: Some(r.odds),
        };
    }
    fn show(
        &mut self,
        ui: &mut Panel,
        team: &[bobai::log::Seen; 4],
        cat: &Catalog,
        art: &mut Art,
        key: (usize, i32),
    ) {
        use bobai::combat;
        let initial = self.key != Some(key);
        if initial {
            *self = Self {
                key: Some(key),
                to: team[0].board.len().saturating_sub(1),
                ..Default::default()
            };
        }
        if let Some(name) = team.iter().find_map(|s| combat::wave_blockers(s).next()) {
            rich(
                ui,
                format!("Simulation unavailable · {}", combat::blocker_detail(name)),
            );
            return;
        }
        if team.iter().any(|s| s.board.is_empty()) {
            ui.label("Missing a combat board.");
            return;
        }
        ui.small("Test one move on either friendly board. The simulation keeps the recorded leads and opening effects.");
        ui.horizontal_wrapped(|ui| {
            for (i, board) in team[..2].iter().enumerate() {
                if ui
                    .selectable_value(&mut self.side, i, format!("{} · {}", i + 1, board.hero))
                    .changed()
                {
                    self.from = 0;
                    self.to = board.board.len() - 1;
                    self.result = None;
                }
            }
        });
        let cards = &team[self.side].board;
        if let Some(proposed) = combat::moved(cards, self.from, self.to) {
            for c in team[2..]
                .iter()
                .flat_map(|v| &v.board)
                .filter(|c| combat::splash_attacker(c))
            {
                let count = |b: &[Card]| bobai::strategy::exposed(b, c).len();
                styled(
                    ui,
                    format!(
                        "{} · vulnerable Taunt neighbors · recorded {} / test {}",
                        c.name,
                        count(cards),
                        count(&proposed)
                    ),
                    16.,
                    HONEY,
                );
            }
        }
        if cards.len() < 2 || combat::position_sensitive(cards, cat) {
            ui.label("Reordering needs two minions and no unsupported positional effects.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Move");
            for (i, c) in cards.iter().enumerate() {
                let r = ui.selectable_value(&mut self.from, i, format!("{} · {}", i + 1, c.name));
                inspect(&r, &c.card_id);
                if r.changed() {
                    self.result = None;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("To slot");
            for i in 0..cards.len() {
                if ui
                    .selectable_value(&mut self.to, i, (i + 1).to_string())
                    .changed()
                {
                    self.result = None;
                }
            }
            if ui
                .add_enabled(self.from != self.to, egui::Button::new("Compare orders"))
                .clicked()
                || initial
            {
                self.result = combat::compare_slots(team, self.side, self.from, self.to, cat);
            }
        });
        if let Some([before, after]) = self.result {
            let line = |[w, t, l]: [i32; 3]| format!("Win {w}%    Tie {t}%    Loss {l}%");
            rich(ui, format!("Recorded order    {}", line(before)));
            ui.colored_label(
                AQUA,
                format!(
                    "Test order             {}    ·    Win {:+} percentage points",
                    line(after),
                    after[0] - before[0]
                ),
            );
            ui.small("600 trials per order · Approximate effects and random outcomes. Small differences can be noise.");
        }
        if let Some(v) = combat::moved(cards, self.from, self.to) {
            art.cards(ui, "TEST ORDER", &v);
        }
    }
}

fn outlook_ui(ui: &mut Panel, rows: impl Iterator<Item = (String, bobai::view::Outlook)>) {
    let mut rows = rows.peekable();
    if rows.peek().is_none() {
        return;
    }
    ui.collapsing("Shop · Now and later",|ui|{
        for (name,info) in rows{
            rich(ui,format!("{name}   ·   Now {}   ·   Later {}",info.now,info.later));
            rich(ui,info.reason);
        }
        ui.small("T Taunt · S Divine Shield · R Reborn · V Venomous or Poisonous · W Windfury. A question mark means scaling is unknown.");
    });
}
fn companions_ui(ui: &mut Panel, cat: &Catalog, s: &bobai::model::State) {
    let samples = s
        .shop
        .iter()
        .filter_map(|c| cat.turns.purchase(s, c).map(|(sample, w)| (c, sample, w)))
        .collect::<Vec<_>>();
    if !samples.is_empty() {
        box_ui(ui, |ui| {
            tag(
                ui,
                format!("FIRESTONE   /   SOLO TURN {}   /   TOP 10% MMR", s.turn),
            );
            for (card, sample, w) in samples {
                let note = if w == 0. { " · display only" } else { "" };
                rich(
                    ui,
                    format!("{} · {}{note}", card.name, sample.graded_label()),
                );
            }
            ui.small("Last patch · Positive means a better average finish than the comparison group. This is an association, not a combat forecast.");
        });
    }
    let (matches, pieces) = cat.companions(s);
    if pieces.is_empty() {
        return;
    }
    box_ui(ui, |ui| {
        tag(ui, "WINNING BOARDS");
        ui.label(format!(
            "{matches} of {} examples share at least two different minions with you",
            cat.winners.len()
        ));
        for (card, n, shop) in pieces.into_iter().take(4) {
            let label = format!("{}   ·   {n}/{matches} matching boards", card.name);
            if shop {
                styled(ui, format!("In shop   ·   {label}"), 16., HONEY);
            } else {
                rich(ui, label);
            }
        }
        ui.small(format!("Battlebytes · Latest sample patch {} · Final boards, no turn or Duos filter. Examples only.",cat.sample_patch));
    });
}
fn score_ui(ui: &mut Panel, card: &bobai::scorecard::Scorecard) -> Option<usize> {
    let mut jump = None;
    box_ui(ui, |ui| {
        tag(ui, "COMBAT RESULTS   /   PERSONAL COMPARISON");
        heading(ui, card.heading());
        ui.small(
            "Resolved fights only. A ≥75% wins, B ≥60%, C ≥45%, D below 45%. Five fights required.",
        );
        for (i, phase) in card.phases.iter().enumerate() {
            ui.horizontal_wrapped(|ui|{
                if card.focus==Some(i){
                    if ui.button("Review first loss").on_hover_text("Largest drop from your earlier same-mode results. Compare the board at the last recorded recruit decision.").clicked(){
                        jump=phase.first_loss;
                    }
                    ui.colored_label(HONEY,phase.summary());
                }else{ui.label(phase.summary());}
            });
        }
    });
    jump
}
struct Desk {
    progress: progress::Progress,
    simulator: simulator::Simulator,
    landscape: Landscape,
    positions: HashMap<usize, Vec<bobai::coach::PositionReview>>,
    show_move: bool,
    sandbox: stages::Sandbox,
    profile: bobai::endgame::Profile,
    lab: Lab,
    cat: Arc<Catalog>,
    root: PathBuf,
    settings: Settings,
    art: Art,
    games: Vec<Finish>,
    records: Vec<(String, Tape)>,
    page: usize,
    game: usize,
    step: usize,
    search: String,
    tribe: String,
    build_filter: String,
    category: usize,
    tier: i32,
    card: usize,
    build: usize,
    layout_zone: usize,
    live: mpsc::Receiver<(View, Option<State>, String)>,
    capture: String,
    history_stamp: Option<std::time::SystemTime>,
    review_stamp: Option<std::time::SystemTime>,
    snapshot: (View, Option<State>),
    task: Option<mpsc::Receiver<String>>,
    status: String,
    combat_review: Option<bobai::combat_review::Review>,
    report: Option<bobai::validation::Report>,
    shot: Option<PathBuf>,
    frames: usize,
}
fn load_combat_review(root: &Path) -> Option<bobai::combat_review::Review> {
    serde_json::from_slice(&fs::read(root.join("combat-review.json")).ok()?).ok()
}
fn load_report(root: &Path) -> Option<bobai::validation::Report> {
    serde_json::from_slice(&fs::read(root.join("validation.json")).ok()?).ok()
}
pub fn open(cat: Catalog, root: &Path, logs: PathBuf) -> Result<()> {
    let cat = Arc::new(cat);
    let db = History::open(root)?;
    let games = db.recent()?;
    let records = db.recordings()?;
    let profile = bobai::endgame::Profile::learn(&records);
    let mut live_profile = profile.clone();
    let (tx, live) = mpsc::sync_channel(1);
    let worker = cat.clone();
    recover(cat.clone(), root, &logs);
    let cache = root.to_owned();
    let preview = env::var_os("BOBAI_CENTRE_TEST").is_some();
    thread::spawn(move || {
        let mut tail = Tail::default();
        tail.parser.recording = !preview;
        let mut synced = None;
        loop {
            let poll = tail.poll(&logs, &worker);
            if let Err(e) = poll {
                if tx
                    .send((View::default(), None, format!("Cannot read log · {e}")))
                    .is_err()
                {
                    break;
                }
            } else if poll.unwrap_or(false) || synced.is_none() {
                let key = (
                    tail.path().to_owned(),
                    tail.parser.completed.len(),
                    tail.parser
                        .completed
                        .last()
                        .map(|r| (r.start.clone(), r.place)),
                );
                let mut capture = if tail.idle || tail.path().as_os_str().is_empty() {
                    "Waiting for an active Power.log".into()
                } else {
                    format!(
                        "Following Power.log · {} decisions this match",
                        tail.parser.decision_count()
                    )
                };
                if synced.as_ref() != Some(&key) {
                    let result = if preview || tail.parser.completed.is_empty() {
                        Ok(0)
                    } else {
                        History::open(&cache).and_then(|mut db| {
                            let n = db.save(tail.path(), &tail.parser.completed)?;
                            if db.take_review_request() {
                                schedule_review(&cache);
                            }
                            Ok(n)
                        })
                    };
                    match result {
                        Ok(n) => {
                            if (n > 0 || !tail.parser.completed.is_empty())
                                && let Ok(records) =
                                    History::open(&cache).and_then(|db| db.recordings())
                            {
                                live_profile = bobai::endgame::Profile::learn(&records);
                            }
                            synced = Some(key);
                        }
                        Err(e) => {
                            synced = None;
                            capture = format!("Save failed · {e}")
                        }
                    }
                }
                let state = if tail.idle {
                    None
                } else {
                    tail.parser.displayed_state(&worker)
                };
                let mut v = bobai::view::live_view(
                    &tail.parser,
                    &worker,
                    tail.idle,
                    None,
                    Some(&live_profile),
                );
                if let Some(s) = &state {
                    live_profile.apply(&mut v, s, &tail.parser);
                }
                if tx.send((v, state, capture)).is_err() {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(450));
        }
    });
    let art = Art {
        images: Images::new(root, &cat),
        textures: Default::default(),
    };
    let app = Desk {
        progress: progress::Progress::new(root, &games),
        simulator: Default::default(),
        landscape: Landscape::default(),
        positions: HashMap::new(),
        show_move: false,
        sandbox: Default::default(),
        profile,
        lab: Lab::default(),
        settings: Settings::load(&root.with_file_name("overlay-rust.json")),
        cat,
        root: root.into(),
        games,
        records,
        live,
        art,
        page: 0,
        game: 0,
        step: 0,
        category: 0,
        tier: 0,
        card: 0,
        build: 0,
        layout_zone: 0,
        tribe: String::new(),
        build_filter: String::new(),
        search: if preview {
            env::var("BOBAI_TEST_SEARCH").unwrap_or_default()
        } else {
            String::new()
        },
        status: String::new(),
        combat_review: load_combat_review(root),
        report: load_report(root),
        task: None,
        snapshot: Default::default(),
        capture: "Checking logs…".into(),
        review_stamp: None,
        history_stamp: fs::metadata(root.join("matches.sqlite3"))
            .and_then(|m| m.modified())
            .ok(),
        shot: env::var_os("BOBAI_CENTRE_TEST").map(Into::into),
        frames: 0,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/bobai.png"))
                    .expect("BobAI icon"),
            )
            .with_inner_size(if preview && env::var_os("BOBAI_TEST_SMALL").is_some() {
                [800., 560.]
            } else {
                [1200., 820.]
            })
            .with_min_inner_size([800., 540.]),
        ..Default::default()
    };
    eframe::run_native(
        tray::CENTRE,
        options,
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            init(&cc.egui_ctx, &app.cat);
            let mut style = (*cc.egui_ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.window_fill = INK;
            style.visuals.popup_shadow.color = Color::from_black_alpha(130);
            style.animation_time = 0.12;
            style.visuals.extreme_bg_color = Color::from_rgb(12, 10, 23);
            style.visuals.widgets.noninteractive.bg_stroke.color = EDGE_LINE;
            for w in [
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
            ] {
                w.corner_radius = egui::CornerRadius::same(7);
                w.bg_fill = SURFACE;
                w.bg_stroke.color = EDGE_LINE;
            }
            // Keep empty checkboxes visible on panels.
            style.visuals.widgets.inactive.bg_fill = Color::from_rgb(74, 64, 104);
            style.visuals.widgets.hovered.weak_bg_fill = Color::from_rgb(82, 64, 107);
            style.visuals.widgets.hovered.bg_stroke.color = LILAC;
            style.visuals.widgets.active.weak_bg_fill = Color::from_rgb(101, 78, 122);
            style.visuals.selection.stroke.color = HONEY;

            style.visuals.panel_fill = INK;
            style.visuals.selection.bg_fill = Color::from_rgb(79, 57, 110);
            style.visuals.widgets.noninteractive.fg_stroke.color = Color::from_rgb(221, 214, 237);
            style.visuals.widgets.inactive.fg_stroke.color = Color::from_rgb(244, 235, 255);
            style.visuals.widgets.inactive.weak_bg_fill = Color::from_rgb(55, 47, 78);
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(15.));
            style.spacing.item_spacing = vec2(10., 7.);
            style.spacing.button_padding = vec2(12., 8.);
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(14.));
            cc.egui_ctx.set_style(style);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
}
fn comparison(ui: &mut Panel, c: &bobai::decision::Comparison) {
    if c.choices.is_empty() {
        return;
    }
    ui.colored_label(
        if c.confidence == "Close call" {
            HONEY
        } else {
            AQUA
        },
        c.headline(),
    );
    ui.collapsing("Compare plans",|ui|{
        ui.small("Points relative to the leading plan. Stats are the modeled change in attack + health before combat. Unknown effects and future shops can change the result.");
        for x in &c.choices {
            styled(ui,&x.text,18.,HONEY);
            // Timewarped baskets buy cards only, so gold and stat changes say nothing.
            rich(ui,if x.sequence.is_empty() {format!("{:+.1} pts",x.points)} else {format!("{:+.1} pts   ·   {}g left   ·   {:+} stats",x.points,x.gold_left,x.board_delta)});
            if x.sequence.len()>1 {rich(ui,format!("Then {}",x.sequence[1..].join(" / ")));}
            rich(ui,&x.reason);
        }
    });
}
impl Desk {
    fn reload(&mut self) -> Result<()> {
        let db = History::open(&self.root)?;
        self.games = db.recent()?;
        self.records = db.recordings()?;
        self.positions.clear();
        self.progress.reload(&self.root, &self.games);
        self.sandbox = Default::default();
        self.show_move = false;
        self.profile = bobai::endgame::Profile::learn(&self.records);
        self.lab = Lab::default();
        self.step = 0;
        self.game = 0;
        self.art.textures.clear();
        self.art.images.cache.clear();
        Ok(())
    }
    fn job(&mut self, cmd: &'static str) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.status = format!("Running {cmd}…");
        thread::spawn(move || {
            let result = env::current_exe().and_then(|p| {
                std::process::Command::new(p.with_file_name("bobai.exe"))
                    .arg(cmd)
                    .creation_flags(0x08000000)
                    .output()
            });
            let _ = tx.send(match result {
                Ok(r) if r.status.success() => String::from_utf8_lossy(&r.stdout).trim().to_owned(),
                Ok(r) => String::from_utf8_lossy(&r.stderr).trim().to_owned(),
                Err(e) => e.to_string(),
            });
        });
    }
    fn overview(&mut self, ui: &mut Panel) {
        self.notices(ui);
        self.home(ui);
        if let Ok(error) = fs::read_to_string(self.root.join("recovery-error.txt"))
            && !error.is_empty()
        {
            ui.colored_label(HONEY, error);
        }
        if self.games.is_empty() {
            ui.label("Play a match or import your Hearthstone logs under Data & learning.");
        }
        ui.add_space(10.);
        if !self.records.is_empty() {
            progress::section(ui, "Who was right? You or BobAI", |ui| {
                self.who_was_right(ui)
            });
            ui.collapsing("Coaching, positioning and gold use", |ui| self.coaching(ui));
        }
        ui.collapsing("Hero and build performance", |ui| {
            for mode in ["solo", "duos"] {
                for kind in ["Hero", "Inferred build"] {
                    let mut grouped = std::collections::BTreeMap::new();
                    for game in self.games.iter().filter(|g| g.mode == mode) {
                        let name = if kind == "Hero" {
                            &game.hero
                        } else {
                            &game.build
                        };
                        if name.is_empty() {
                            continue;
                        }
                        let item = grouped.entry(name).or_insert((0, 0, 0));
                        item.0 += 1;
                        item.1 += game.place;
                        item.2 += i32::from(game.place == 1);
                    }
                    if grouped.is_empty() {
                        continue;
                    }
                    tag(ui, format!("{mode}   /   {kind}"));
                    for (name, (n, sum, w)) in grouped {
                        rich(
                            ui,
                            format!(
                                "{name}   ·   {n} played   ·   {w} won   ·   {:.2} average",
                                sum as f64 / n as f64
                            ),
                        );
                    }
                }
            }
        });
    }
    fn coaching(&mut self, ui: &mut Panel) {
        if let Some((_, tape)) = self.records.first() {
            if let Some(i) = score_ui(ui, &tape.scorecard(&self.records[1..])) {
                self.game = 0;
                self.step = i;
                self.page = 2;
            }
            if self.profile.complete > 0 {
                box_ui(ui, |ui| {
                    tag(
                        ui,
                        format!(
                            "DUOS   /   TURN 9+   /   {} COMPLETE FIGHTS",
                            self.profile.complete
                        ),
                    );
                    ui.label(self.profile.summary());
                    if let Some((game, i)) = self.profile.review {
                        let turn = self.records[game].1.steps[i].state.turn;
                        if ui
                            .button(format!("Review latest loss with a stat gap · T{turn}"))
                            .clicked()
                        {
                            self.game = game;
                            self.step = i;
                            self.page = 2;
                        }
                    }
                });
            }
            if let Some(r) = self
                .positions
                .entry(0)
                .or_insert_with(|| tape.position_reviews(&self.cat))
                .first()
            {
                box_ui(ui, |ui| {
                    tag(ui, "POSITIONING   /   SIMULATED ALTERNATIVE");
                    if link_button(ui, &r.label).clicked() {
                        self.game = 0;
                        self.step = r.step;
                        self.page = 2;
                        self.lab.load_move(0, r);
                        self.show_move = true;
                    }
                    ui.small(
                    "Recorded opening boards · 600 trials per order. Select to inspect the move.",
                );
                });
            }
            let highlights = tape.highlights();
            if !highlights.is_empty() {
                box_ui(ui, |ui| {
                    tag(ui, "LATEST REPLAY   /   DECISIONS TO REVIEW");
                    ui.small("Reconstructed buys before lost fights. The outcome with a different play is unknown.");
                    for h in highlights {
                        if link_button(ui, &h.title).clicked() {
                            self.game = 0;
                            self.step = h.index;
                            self.page = 2;
                        }
                        rich(ui, &h.detail);
                    }
                });
            }
            let turns = tape.economy();
            if let Some(t) = turns.iter().max_by_key(|t| t.gold).filter(|t| t.gold > 0) {
                box_ui(ui, |ui| {
                    tag(ui, "LATEST REPLAY   /   REFRESHES");
                    rich(
                        ui,
                        format!(
                            "{} refreshes   ·   {} free   ·   ~{}g spent   ·   {} turns below buy price after rolling",
                            turns.iter().map(|t| t.rolls).sum::<usize>(),
                            turns.iter().map(|t| t.free).sum::<usize>(),
                            turns.iter().map(|t| t.gold).sum::<i64>(),
                            turns.iter().filter(|t| t.reserve_break.is_some()).count()
                        ),
                    );
                    if ui
                        .button(format!(
                            "Review highest spend   ·   Turn {}   ·   ~{}g",
                            t.turn, t.gold
                        ))
                        .clicked()
                    {
                        self.game = 0;
                        self.step = t.first_roll.unwrap_or(t.first);
                        self.page = 2;
                    }
                });
            }
        }
    }
    fn replay(&mut self, ui: &mut Panel) {
        if self.records.is_empty() {
            ui.label("Import games under Data & learning to reconstruct decisions.");
            return;
        }
        egui::ComboBox::from_id_salt("games")
            .width(400.)
            .selected_text(&self.records[self.game].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in self.records.iter().enumerate() {
                    if ui.selectable_value(&mut self.game, i, name).changed() {
                        self.step = 0
                    }
                }
            });
        let tape = &self.records[self.game].1;
        if tape.steps.is_empty() {
            return;
        }
        let moves = self
            .positions
            .entry(self.game)
            .or_insert_with(|| tape.position_reviews(&self.cat));
        ui.collapsing("Positioning and losses to review", |ui| {
            for r in moves {
                if link_button(ui, &r.label).clicked() {
                    self.step = r.step;
                    self.lab.load_move(self.game, r);
                    self.show_move = true;
                }
            }
            let highlights = tape.highlights();
            if !highlights.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Review losses");
                    for h in highlights {
                        if link_button(ui, &h.title).clicked() {
                            self.step = h.index;
                        }
                        rich(ui, &h.detail);
                    }
                });
            }
        });
        let preview_lab = self.shot.is_some() && env::var_os("BOBAI_TEST_LAB").is_some();
        if preview_lab
            && let Some(i) = tape.steps.iter().position(|step| {
                tape.teams.get(&step.state.turn).is_some_and(|b| {
                    b[0].board.len() >= 3
                        && !bobai::combat::position_sensitive(&b[0].board, &self.cat)
                        && b.iter()
                            .all(|v| bobai::combat::wave_blockers(v).next().is_none())
                })
            })
        {
            self.step = i;
        }
        if self.shot.is_some()
            && env::var_os("BOBAI_TEST_BOARD").is_some()
            && let Some(i) = tape.steps.iter().position(|step| {
                step.state.board.len() == 7 && step.state.shop.len() >= 5 && step.state.gold >= 3
            })
        {
            self.step = i;
        }
        let max = tape.steps.len() - 1;
        if self.shot.is_some()
            && let Ok(raw) = env::var("BOBAI_TEST_DECISION")
            && let Ok(n) = raw.parse::<usize>()
        {
            self.step = n.saturating_sub(1);
        }
        self.step = self.step.min(max);
        timeline(ui, tape, &mut self.step);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Previous").clicked() {
                self.step = self.step.saturating_sub(1)
            }
            ui.add(egui::Slider::new(&mut self.step, 0..=max).show_value(false));
            if ui.button("Next").clicked() {
                self.step = (self.step + 1).min(max)
            }
            rich(ui, format!("Decision {} / {}", self.step + 1, max + 1));
        });
        ui.horizontal_wrapped(|ui| {
            for (label, list, tip) in [
                (
                    "Next disagreement",
                    tape.disagreements(),
                    "Decisions where you did something else, not the same moves in another order.",
                ),
                (
                    "Next mistake",
                    tape.mistakes(),
                    "Turns you lost after refreshing or leveling past a buy BobAI wanted.",
                ),
            ] {
                let button = egui::Button::new(format!("{label} · {}", list.len()));
                if ui
                    .add_enabled(!list.is_empty(), button)
                    .on_hover_text(tip)
                    .clicked()
                    && let Some(i) = bobai::insights::next_after(&list, self.step)
                {
                    self.step = i;
                }
            }
        });
        self.progress
            .odds_graph(ui, self.game, tape, &self.cat, &mut self.step);
        let turns = tape.economy();
        let turn = tape.steps[self.step].state.turn;
        if let Some(t) = turns.iter().find(|t| t.turn == turn) {
            ui.horizontal_wrapped(|ui|{
                let count = |n: usize, word: &str, suffix: &str| format!("{n} {word}{}", if n == 1 { "" } else { suffix });
                chip(ui, "Buys", count(t.buys, "buy", "s"));
                chip(ui, "Passes", count(t.passes, "pass", "es"));
                chip(ui, "Refreshes", format!("{} · {} free", count(t.rolls, "refresh", "es"), t.free));
                chip(ui, "Refresh spend", format!("~{} spent", t.gold));
                if let Some(i)=t.reserve_break && ui.button("Below buy price").on_hover_text("Jump to the first refresh that left less than a standard minion costs, before sales or discounts.").clicked(){self.step=i;}
            });
        }
        let step = &tape.steps[self.step];
        let s = &step.state;
        box_ui(ui, |ui| {
            resources(ui, s);
            ui.add_space(4.);
            let matched = step.matched_refresh();
            let mut row = |k: &str, name: &str, color, badge: bool| {
                ui.horizontal_top(|ui| {
                    ui.add_sized(
                        [78., 22.],
                        egui::Label::new(Text::new(k).size(14.).strong().color(MUTED)),
                    );
                    ui.horizontal_wrapped(|ui| {
                        styled(ui, name, 20., color);
                        if badge {
                            ui.label(Text::new("Matched advice").color(AQUA).strong());
                        }
                    });
                });
            };
            row("PLAYED", &step.actual(), Color::WHITE, matched);
            if !matched {
                row("ADVICE", &step.suggested, HONEY, false);
            }
            rich(ui, &step.detail);
            comparison(ui, &step.comparison);
            if step.comparison.choices.is_empty() && s.phase == "recruit" {
                ui.collapsing("Re-evaluate with current planner",|ui|{
                    ui.small("Uses the saved state and partner board. Historical opponent scouting and personal adjustments are unavailable.");
                    let id=ui.id().with((&self.records[self.game].0,self.step));
                    let line=ui.data_mut(|d| d.get_temp::<Vec<bobai::planner::Action>>(id)).unwrap_or_else(||{
                        let plan=step.reconsider(&self.cat);
                        ui.data_mut(|d|d.insert_temp(id,plan.clone())); plan
                    });
                    if let Some(a)=line.first(){styled(ui,&a.text,18.,HONEY);rich(ui,&a.detail);comparison(ui,&a.comparison);}
                });
            }
            if step.action == "ROLL" {
                let budget = bobai::economy::Budget::new(s);
                let hint = budget.hint();
                if !step.detail.contains(&hint) {
                    ui.colored_label(
                        if budget.crosses_reserve { HONEY } else { AQUA },
                        format!("Before this refresh   ·   {hint}"),
                    );
                }
            }
        });
        stages::show(ui, &mut self.art, &self.cat, tape, self.game, s.turn);
        self.sandbox.show(
            ui,
            &self.cat,
            tape,
            &self.records[self.game].0,
            s.turn,
            self.shot.is_some() && env::var_os("BOBAI_TEST_TRACE").is_some(),
        );
        for (name, cards) in [
            ("OFFERS", &s.choices),
            ("SHOP", &s.shop),
            ("BOARD", &s.board),
            ("HAND", &s.hand),
            ("PARTNER   /   LAST SEEN", &step.ally),
        ] {
            self.art.cards(ui, name, cards)
        }
        ui.collapsing("Refresh history and triple opportunities",|ui|{
            ui.small("Select a turn to see its first refresh. Estimates use logged selections and prices. A refresh may be intentional even with a triple available.");
            ui.horizontal_wrapped(|ui|{
                for t in &turns {
                    if let Some(i)=t.first_roll && ui.selectable_label(turn==t.turn, format!("T{}  ~{}g",t.turn,t.gold)).clicked(){self.step=i;}
                }
            });
            for t in &turns {
                for (i,name) in &t.triples {
                    if link_button(ui,format!("T{}   ·   Refreshed past {name}   ·   Two copies owned",t.turn)).clicked(){self.step = *i;}
                }
            }
        });
        if !s.choices.is_empty() {
            ui.collapsing("Current offer ranking", |ui| {
                for (i, offer) in bobai::planner::ranked_offers(s, &self.cat)
                    .iter()
                    .enumerate()
                {
                    let picked = if offer.card.entity_id == step.played {
                        " · picked"
                    } else {
                        ""
                    };
                    rich(
                        ui,
                        format!("{}. {}{picked}  {}", i + 1, offer.card.name, offer.reason),
                    );
                }
            });
        }
        if s.phase == "recruit" && !s.alternate && s.choices.is_empty() {
            let seen = step.ally_turn.map(|turn| bobai::log::Seen {
                turn,
                board: step.ally.clone(),
                ..Default::default()
            });
            let partner = bobai::planner::Partner::new(s, &self.cat, seen.as_ref(), None);
            let own = bobai::planner::fit(&s.board, &self.cat).map(|x| x.0);
            outlook_ui(
                ui,
                s.shop.iter().filter(|c| c.minion()).map(|c| {
                    (
                        c.name.clone(),
                        bobai::view::outlook(c, &self.cat, own, partner.build),
                    )
                }),
            );
        }
        companions_ui(ui, &self.cat, s);
        if let Some(outcome) = tape.fights.get(&s.turn) {
            rich(ui, format!("Turn {} combat · {}", s.turn, outcome));
        }
        if !step.time.is_empty() {
            rich(
                ui,
                format!(
                    "{}   ·   reconstructed with v{}   ·   {}",
                    step.time,
                    tape.engine,
                    step.plan.join("  /  ").replace('→', "to")
                ),
            );
        }
        if let Some(pace) = bobai::coach::pace(s, &self.records[self.game + 1..]) {
            rich(ui,pace).on_hover_text("Compared with the last logged recruit decision in each prior game. Raw stats exclude effects and partner boards.");
        }
        let hits = tape
            .attacks
            .iter()
            .filter(|hit| hit.turn == s.turn)
            .collect::<Vec<_>>();
        if !hits.is_empty() {
            ui.collapsing(format!("Recorded attacks · Turn {} · {} exchanges",s.turn,hits.len()),|ui|{
                ui.small("Stats at target confirmation. HP is shown in attacker / defender order when the attack flag clears. Missing events are skipped.");
                let mut wave=0;
                for (i,hit) in hits.iter().enumerate(){
                    if wave!=hit.wave {
                        wave=hit.wave;
                        tag(ui,format!("WAVE {wave}   /   {}",if hit.ours{"YOUR BOARD"}else{"PARTNER BOARD"}));
                    }
                    let hp=hit.after.map(|(a,b)|format!("   ·   HP {a} / {b}")).unwrap_or_default();
                    styled(ui,format!("{}   {} → {}{hp}",i+1,hit.attacker,hit.defender),16.,if hit.friendly{AQUA}else{ROSE});
                }
            });
        }
        let mut effects = std::collections::BTreeSet::new();
        let mut powers = std::collections::BTreeSet::new();
        let mut secrets = std::collections::BTreeSet::new();
        for b in tape
            .waves
            .iter()
            .filter(|w| w.left.turn == s.turn)
            .flat_map(|w| [&w.left, &w.right])
        {
            if let Some(d) = b.deity
                && let Some(name) = d.name()
                && b.board.iter().any(|c| c.is("ABERRATION"))
                && secrets.insert((&b.hero, name))
            {
                styled(
                    ui,
                    format!(
                        "{} · {} {}/{} · {} deaths left",
                        b.hero, name, d.attack, d.health, d.remaining
                    ),
                    17.,
                    AQUA,
                );
            }
            for key in &b.secrets {
                if secrets.insert((&b.hero, key)) {
                    styled(
                        ui,
                        format!("{} · Secret · {}", b.hero, bobai::combat::secret_name(key)),
                        17.,
                        AQUA,
                    );
                }
            }
            for c in &b.board {
                if c.divine_shield && c.combat.extra_shields > 0 {
                    rich(
                        ui,
                        format!(
                            "{} · {} · Divine Shield absorbs {} hits",
                            b.hero,
                            c.name,
                            1 + u16::from(c.combat.extra_shields)
                        ),
                    );
                }
                if let Some(n) = c.rituals
                    && effects.insert(c.entity_id)
                {
                    rich(
                        ui,
                        format!("{} · {} · {n} Unholy Ritual stacks", b.hero, c.name),
                    );
                    rich(
                        ui,
                        "Each trigger attempts one Skeleton per stack. Excess summons can buff Catacomb Crasher boards.",
                    );
                }
                if c.name == "Timewarped Rylak" && effects.insert(c.entity_id) {
                    rich(
                        ui,
                        format!("{} · Rylak triggers adjacent Battlecries", b.hero),
                    );
                }
            }
            if let Some(n) = b.whelp
                && powers.insert(&b.hero)
            {
                rich(
                    ui,
                    format!(
                        "{} · Broodmother · Next Whelp {n}/{n} at first sighting",
                        b.hero
                    ),
                );
                rich(
                    ui,
                    "Every fourth friendly death summons a Whelp that attacks immediately. The next Whelp gains +1/+1.",
                );
            }
        }
        let blockers = tape
            .waves
            .iter()
            .filter(|w| w.left.turn == s.turn)
            .flat_map(|w| [&w.left, &w.right])
            .flat_map(bobai::combat::wave_blockers)
            .collect::<std::collections::BTreeSet<_>>();
        if !blockers.is_empty() {
            styled(
                ui,
                format!(
                    "Missing combat details · {}",
                    blockers
                        .into_iter()
                        .map(bobai::combat::blocker_detail)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                16.,
                HONEY,
            );
        }
        if let Some(team) = tape.teams.get(&s.turn) {
            egui::CollapsingHeader::new("Test Duos positioning")
                .default_open(preview_lab)
                .open(std::mem::take(&mut self.show_move).then_some(true))
                .show(ui, |ui| {
                    self.lab
                        .show(ui, team, &self.cat, &mut self.art, (self.game, s.turn));
                });
            ui.collapsing("All four combat boards", |ui| {
                for (role, seen) in [
                    "Our first board",
                    "Our second board",
                    "Their first board",
                    "Their second board",
                ]
                .into_iter()
                .zip(team)
                {
                    self.art
                        .cards(ui, &format!("{role} · {}", seen.hero), &seen.board);
                }
            });
        } else if tape.waves.iter().any(|w| w.left.turn == s.turn) {
            ui.collapsing("Observed combat waves", |ui| {
                for wave in tape.waves.iter().filter(|w| w.left.turn == s.turn) {
                    self.art.cards(ui, &wave.left.hero, &wave.left.board);
                    self.art.cards(ui, &wave.right.hero, &wave.right.board);
                }
            });
        }
        ui.collapsing("Combat grade and personal comparison", |ui| {
            if let Some(i) = score_ui(ui, &tape.scorecard(&self.records[self.game + 1..])) {
                self.step = i;
            }
        });
        ui.collapsing("Match review", |ui| {
            for line in tape.report() {
                rich(ui, line);
            }
        });
    }

    fn browse(&mut self, ui: &mut Panel) {
        let hide_solo = self.hide_solo();
        ui.horizontal_wrapped(|ui| {
            for (i, k) in ["All", "Minions", "Spells", "Heroes"].iter().enumerate() {
                if ui.selectable_value(&mut self.category, i, *k).changed() {
                    self.card = 0;
                    self.tier = 0;
                    self.tribe.clear();
                }
            }
            ui.separator();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Name, tribe or card text"),
                )
                .changed()
            {
                self.card = 0
            }
        });
        if self.category != 3 {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_value(&mut self.tier, 0, "Any tier").changed() {
                    self.card = 0;
                }
                for i in 1..=7 {
                    if ui
                        .selectable_value(
                            &mut self.tier,
                            i,
                            Text::new(format!("Tier {i}")).color(LILAC),
                        )
                        .changed()
                    {
                        self.card = 0;
                    }
                }
            });
        }
        if matches!(self.category, 0 | 1) {
            let tribes = self
                .cat
                .cards
                .values()
                .filter(|d| d.is_pool_minion)
                .flat_map(|d| d.tribes.iter())
                .collect::<std::collections::BTreeSet<_>>();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.tribe.is_empty(), "All tribes")
                    .clicked()
                {
                    self.tribe.clear();
                    self.card = 0;
                }
                for t in tribes {
                    if ui
                        .selectable_label(&self.tribe == t, Text::new(t).color(AQUA))
                        .clicked()
                    {
                        self.tribe = t.clone();
                        self.card = 0;
                    }
                }
            });
        }
        let q = self.search.trim().to_lowercase();
        let mut cards = self
            .cat
            .cards
            .values()
            .filter(|d| {
                (match self.category {
                    1 => d.is_pool_minion,
                    2 => d.is_pool_spell,
                    3 => d.card_type == "HERO",
                    _ => d.is_pool_minion || d.is_pool_spell || d.card_type == "HERO",
                }) && (self.tribe.is_empty() || d.tribes.contains(&self.tribe))
                    && (self.tier == 0 || d.tier == self.tier)
                    && (q.is_empty()
                        || format!("{} {} {}", d.name, d.tribes.join(" "), d.text)
                            .to_lowercase()
                            .contains(&q))
            })
            .collect::<Vec<_>>();
        cards.sort_by_key(|d| (d.card_type == "HERO", d.tier, &d.name, &d.card_id));
        if cards.is_empty() {
            ui.label("No cards match these filters.");
            return;
        }
        ui.columns(2, |cols| {
            cols[0].small(format!("{} {}    ·    Hover to compare",cards.len(),if cards.len()==1{"result"}else{"results"}));
            self.art.gallery(&mut cols[0],&cards,&mut self.card,("catalog",self.category,self.tier,&self.search,&self.tribe));
            if let Some(d) = cards.get(self.card) {
                box_ui(&mut cols[1], |ui| {
                    let r=ui.label(Text::new(&d.name).size(22.).color(BLUE));inspect(&r,&d.card_id);def_stats(ui,d);
                    ui.vertical_centered(|ui|self.art.draw(ui,&d.card_id,202.));
                    tag(ui,format!("{}    {}",d.card_type.replace("BATTLEGROUND_SPELL","TAVERN SPELL"),d.tribes.join(" / ")));
                    rich(ui,&d.text);
                    for link in self.cat.previews(&d.card_id).iter().skip(1){
                        let other=link.card;
                        if link.label=="Hero power"{continue;}
                        ui.separator();
                        ui.horizontal_top(|ui|{
                            self.art.draw(ui,&other.card_id,82.);
                            ui.vertical(|ui|{
                                tag(ui,link.label);
                                let r=ui.label(Text::new(&other.name).size(17.).color(BLUE));inspect(&r,&other.card_id);
                                def_stats(ui,other);
                                rich(ui,&other.text);
                            });
                        });
                    }
                    if !hide_solo && self.cat.turns.fresh() && let Some(turns)=self.cat.turns.cards.get(&d.card_id){
                        ui.collapsing("Firestone · Solo results by turn",|ui|{
                            ui.small("Top 10% MMR · Last patch · Positive means a better finish. At least 50 plays. Comparisons require 50 in each group.");
                            for (turn,sample) in turns {
                                let averages=sample.comparison.map_or_else(String::new,|other|format!("{:.2} vs {other:.2} · ",sample.avg));
                                rich(ui,format!("T{turn} · {averages}{}",sample.graded_label()));
                            }
                        });
                    }
                    if let Some((avg,n))=self.cat.finishes.get(&d.card_id){
                        rich(ui,format!("Average finish {avg:.2} · {n} final boards"));
                        ui.small(format!("Battlebytes · Latest sample patch {} · Includes late pickups. No purchase timing data.",self.cat.sample_patch));
                    }
                    if d.card_type == "HERO"
                        && let Some(power) = d
                            .hero_power_dbf_id
                            .and_then(|id| self.cat.by_db.get(&id))
                            .and_then(|id| self.cat.cards.get(id))
                    {
                        rich(ui,&power.name);
                        rich(ui,&power.text);
                    }
                });
            }
        });
    }
    fn strategy(&mut self, ui: &mut Panel) {
        let pin = load_pin(&self.root, &self.cat);
        if let Some(name) = &pin {
            ui.horizontal_wrapped(|ui| {
                styled(ui, format!("PINNED   ·   {name}"), 17., HONEY);
                if ui.button("View build").clicked() {
                    self.build_filter.clear();
                    self.build = self
                        .cat
                        .builds
                        .iter()
                        .position(|b| b.name == *name)
                        .unwrap_or(0);
                }
                if ui.button("Unpin").clicked()
                    && let Err(e) = save_pin(&self.root, None)
                {
                    self.status = e.to_string();
                }
            });
        }
        ui.horizontal(|ui| {
            tag(ui, "BUILD LIBRARY");
            ui.add(
                egui::TextEdit::singleline(&mut self.build_filter)
                    .hint_text("Build, tribe or card")
                    .desired_width(250.),
            );
            if !self.build_filter.is_empty() && ui.button("Clear").clicked() {
                self.build_filter.clear();
            }
        });
        let q = self.build_filter.trim().to_lowercase();
        let choices = self
            .cat
            .builds
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                q.is_empty()
                    || b.engines
                        .iter()
                        .chain(&b.support)
                        .chain([&b.name, &b.tribe])
                        .any(|s| s.to_lowercase().contains(&q))
            })
            .collect::<Vec<_>>();
        let Some(&(first, _)) = choices.first() else {
            ui.label("No matching builds");
            return;
        };
        if !choices.iter().any(|(i, _)| *i == self.build) {
            self.build = first;
        }
        let cols = (ui.available_width() / 194.) as usize;
        let cols = cols.clamp(1, 5);
        for row in choices.chunks(cols) {
            ui.columns(cols, |uis| {
                for (ui, &(i, b)) in uis.iter_mut().zip(row) {
                    let selected = self.build == i;
                    let (rect, resp) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 64.), egui::Sense::click());
                    if resp.clicked() {
                        self.build = i;
                    }
                    ui.painter().rect_filled(
                        rect,
                        9.,
                        if selected {
                            Color::from_rgb(32, 71, 73)
                        } else if resp.hovered() {
                            Color::from_rgb(57, 49, 83)
                        } else {
                            SURFACE
                        },
                    );
                    let mut left = rect.left() + 10.;
                    if let Some(d) = b.engines.iter().find_map(|n| {
                        self.cat
                            .cards
                            .values()
                            .find(|d| d.is_pool_minion && &d.name == n)
                    }) && self.art.thumbnail(
                        ui,
                        &d.card_id,
                        egui::Rect::from_min_size(rect.min + vec2(5., 3.), vec2(40., 58.)),
                    ) {
                        left += 42.;
                    }
                    let bounds = egui::Rect::from_min_max(
                        egui::pos2(left, rect.top() + 3.),
                        rect.max - vec2(5., 3.),
                    );
                    let font = egui::FontId::proportional(16.);
                    let text = ui.painter().layout(
                        b.name.clone(),
                        font,
                        if selected { AQUA } else { CREAM },
                        bounds.width(),
                    );
                    ui.painter().with_clip_rect(bounds).galley(
                        egui::pos2(left, rect.center().y - text.size().y / 2.),
                        text,
                        CREAM,
                    );
                    resp.on_hover_text(&b.tactic);
                }
            });
        }
        ui.add_space(8.);
        let Some(b) = self.cat.builds.get(self.build) else {
            return;
        };
        box_ui(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                heading(ui, &b.name);
                if pin.as_ref() != Some(&b.name)
                    && ui
                        .button(if pin.is_some() {
                            "Switch pin"
                        } else {
                            "Pin to overlay"
                        })
                        .clicked()
                    && let Err(e) = save_pin(&self.root, Some(&b.name))
                {
                    self.status = e.to_string();
                }
            });
            rich(ui, &b.tactic);
            ui.small("Pin a build to highlight key cards in gold and support cards in blue in the Tavern and Discover offers.");
        });
        for (label, list) in [("KEY CARDS", &b.engines), ("SUPPORT", &b.support)] {
            ui.add_space(6.);
            if list.is_empty() {
                continue;
            }
            styled(
                ui,
                label,
                15.,
                if label == "KEY CARDS" { HONEY } else { BLUE },
            );
            for name in list {
                box_ui(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(d) = self
                            .cat
                            .cards
                            .values()
                            .find(|d| d.is_pool_minion && d.name == *name)
                        {
                            self.art.draw(ui, &d.card_id, 86.);
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    styled(
                                        ui,
                                        name,
                                        18.,
                                        if label == "KEY CARDS" { HONEY } else { BLUE },
                                    );
                                    def_stats(ui, d);
                                    if let Some(s) =
                                        self.snapshot.1.as_ref().filter(|s| {
                                            matches!(s.phase.as_str(), "recruit" | "pick")
                                        })
                                    {
                                        let loc = build_locations(s, name);
                                        if !loc.is_empty() {
                                            styled(ui, loc, 15., AQUA);
                                        }
                                    }
                                });
                                rich(ui, &d.text);
                            });
                        } else {
                            rich(ui, format!("{name}   ·   Outside current pool"));
                        }
                    });
                });
            }
        }
        if let Some((grade, names)) = self.cat.guides.get(&b.guide) {
            ui.separator();
            rich(
                ui,
                format!("Firestone  ·  {grade}  ·  {}", names.join(", ")),
            );
        }
    }
    fn layout(&mut self, ui: &mut Panel) {
        let hide_solo = self.hide_solo();
        let s = &mut self.settings;
        ui.label("Drag the panels and card rows. Save to apply to the running overlay.");
        ui.horizontal(|ui| {
            for (i, name) in ["Tavern", "Offers", "Heroes", "Timewarp"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.layout_zone, i, *name);
            }
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 236.), egui::Sense::hover());
        ui.painter().rect_filled(r, 10., SURFACE);

        for &(i, ref label) in &ROWS {
            if (i < 3 && self.layout_zone != 0) || (i >= 3 && i != self.layout_zone + 2) {
                continue;
            }
            let row = s.row_mut(i);
            let pos = r.min
                + vec2(
                    row[0] as f32 * r.width() / 1000.,
                    row[1] as f32 * r.height() / 1000.,
                );
            let rect = egui::Rect::from_center_size(pos, vec2(88., 22.));
            let response = ui.interact(rect, ui.id().with(i), egui::Sense::drag());
            if response.dragged()
                && let Some(pt) = response.interact_pointer_pos()
            {
                row[0] = ((pt.x - r.left()) / r.width() * 1000.).clamp(40., 960.) as i32;
                row[1] = ((pt.y - r.top()) / r.height() * 1000.).clamp(40., 960.) as i32;
            }
            ui.painter().rect_filled(rect, 5., INK);
            ui.painter().text(
                pos,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(13.),
                AQUA,
            );
        }
        let game = unsafe { FindWindowW(null(), wide("Hearthstone").as_ptr()) };
        let bounds = unsafe { bounds(game) };
        let scale = vec2(
            r.width() / (bounds.right - bounds.left).max(1) as f32,
            r.height() / (bounds.bottom - bounds.top).max(1) as f32,
        );
        for (i, (label, p, w)) in [
            ("Tracker", &mut s.tracker, super::TRACKER_WIDTH as f32),
            ("Advisor", &mut s.advisor, 378.),
        ]
        .into_iter()
        .enumerate()
        {
            let size = vec2((w * scale.x).max(70.), 72.);
            let xy = if p[0] < 0 {
                vec2(if i == 0 { 8. } else { r.width() - size.x - 8. }, 44.)
            } else {
                vec2(
                    (p[0] - bounds.left) as f32 * scale.x,
                    (p[1] - bounds.top) as f32 * scale.y,
                )
            };
            let rect = egui::Rect::from_min_size(r.min + xy, size);
            let response = ui.interact(rect, ui.id().with(label), egui::Sense::drag());
            if response.dragged() {
                let pt = (xy + response.drag_delta())
                    .max(vec2(0., 0.))
                    .min(r.size() - size);
                *p = [
                    bounds.left + (pt.x / scale.x) as i32,
                    bounds.top + (pt.y / scale.y) as i32,
                ]
            }
            ui.painter()
                .rect_filled(rect, 6., Color::from_rgb(73, 56, 95));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(14.),
                HONEY,
            );
        }
        ui.add_space(8.);
        ui.columns(3, |cols| {
            for (col, (k, flags)) in cols.iter_mut().zip([
                (
                    "PANELS",
                    vec![
                        ("Tracker", &mut s.enabled),
                        ("Keep visible when unfocused", &mut s.keep_visible),
                        ("Counters", &mut s.counters),
                        ("Artwork", &mut s.images),
                        ("Previews", &mut s.previews),
                    ],
                ),
                (
                    "CARDS",
                    vec![
                        ("Badges", &mut s.show),
                        ("Key cards before pinning", &mut s.key_alerts),
                        ("Pairs and passes", &mut s.extras),
                        ("Threats", &mut s.threats),
                        ("Offers", &mut s.picks),
                    ],
                ),
                (
                    "DETAIL",
                    vec![
                        ("Focus view", &mut s.focus),
                        ("Compact", &mut s.compact),
                        ("Metrics", &mut s.metrics),
                        ("Solo shop grades", &mut s.grades),
                        ("Now and later", &mut s.outlook),
                    ],
                ),
            ]) {
                box_ui(col, |ui| {
                    tag(ui, k);
                    for (name, flag) in flags
                        .into_iter()
                        .filter(|(name, _)| !hide_solo || *name != "Solo shop grades")
                    {
                        ui.checkbox(flag, name);
                    }
                });
            }
        });
        ui.collapsing("How to read the overlay",|ui|{ui.small("Focus keeps the next plays and one priority tip. Select Details on the advisor for all notes and card metrics.");ui.small("Now shows stats and keywords. Later shows potential growth. Solo grades reflect historical placements, not a guarantee.");});
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut s.hotkeys, "Hotkeys in Hearthstone")
                .on_hover_text("Ctrl+Shift+B hides or shows BobAI. Ctrl+Shift+F switches Focus and Details. Ctrl+Shift+Left and Right change tabs.");
            let mut hide = s.hide_solo.unwrap_or(self.progress.duos_only);
            if ui
                .checkbox(&mut hide, "Hide Solo-only sections")
                .on_hover_text("On by default when all your saved games are Duos. Solo games still show everything in the overlay.")
                .changed()
            {
                s.hide_solo = Some(hide);
            }
        });
        ui.small("Hotkeys: Ctrl+Shift+B hide or show · Ctrl+Shift+F Focus or Details · Ctrl+Shift+Left / Right change tab");
        ui.collapsing("Fine-tune position and spacing", |ui| {
            for &(i, label) in &ROWS {
                ui.horizontal(|ui| {
                    ui.label(label);
                    for (j, k) in ["x", "y", "spacing"].iter().enumerate() {
                        ui.add(
                            egui::DragValue::new(&mut s.row_mut(i)[j])
                                .range(40..=960)
                                .prefix(format!("{k}  ")),
                        );
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            let cfg = self.root.with_file_name("overlay-rust.json");
            if ui.button("Save layout").clicked() {
                self.status = match serde_json::to_vec(s)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| fs::write(&cfg, bytes).map_err(|e| e.to_string()))
                {
                    Ok(()) => "Layout saved".into(),
                    Err(e) => e,
                }
            }
            if ui.button("Reload").clicked() {
                *s = Settings::load(&cfg)
            }
            if ui.button("Reset preview").clicked() {
                *s = Default::default()
            }
        });
    }
    fn validation(&mut self, ui: &mut Panel) {
        box_ui(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tag(ui, "COMBAT REPLAY CHECK");
                if ui
                    .add_enabled(
                        self.task.is_none(),
                        egui::Button::new("Check saved combats"),
                    )
                    .clicked()
                {
                    self.job("combat-check");
                }
            });
            ui.small("Completed games are checked automatically on this computer.");
            if let Ok(err) = fs::read_to_string(self.root.join("combat-check-error.txt")) {
                ui.colored_label(ROSE, format!("Last check failed · {err}"));
            }
            let Some(check) = &self.combat_review else {
                ui.small("Compare simulated outcomes with saved matches, including games without Power logs.");
                return;
            };
            ui.small(format!(
                "Last check · v{} · {} games · {} inferred handoffs",
                check.version, check.games, check.transitions
            ));
            metrics(
                ui,
                &[
                    ("Waves", format!("{}/{}", check.simulated, check.waves)),
                    ("Skipped", (check.waves - check.simulated).to_string()),
                    (
                        "Decisive teams",
                        format!("{}/{}", check.checked, check.teams),
                    ),
                    ("Review", check.flags.len().to_string()),
                ],
            );
            let reg = &check.regression;
            if check.calibration.rounds > 0 {
                ui.collapsing("Duos win calibration",|ui|{
                    rich(ui,check.calibration.summary());
                    ui.small("Only decided team fights with nonzero win or loss odds. Estimated win rate excludes ties. Lower Brier scores are better.");
                    ui.horizontal_wrapped(|ui|{
                        for (i,&(wins,n)) in check.calibration.bins.iter().enumerate(){
                            if n>0 {chip(ui,"Wins",format!("{}–{}% · {wins}/{n} won",20*i,20*i+20));}
                        }
                    });
                });
            }
            if !reg.cases.is_empty() {
                if reg.regressed > 0 {
                    ui.colored_label(
                        ROSE,
                        format!(
                            "Previously reproduced cases now failing · {}",
                            reg.regressed
                        ),
                    );
                }
                ui.collapsing(format!("Saved regression cases · {} reproduced of {}",reg.passed,reg.cases.len()),|ui|{
                    ui.small("A case passes when at least one trial matches the observed result or handoff. Missing inputs are tracked separately.");
                    for line in &reg.cases { rich(ui,line); }
                });
            }
            if check.stalemates > 0 {
                ui.small(format!(
                    "Handoffs consistent with a stalemate and one remaining partner · {}",
                    check.stalemates
                ));
            }
            if !check.diagnoses.is_empty() {
                egui::CollapsingHeader::new(format!("Investigate unusual results · {}",check.diagnoses.len())).default_open(true).show(ui,|ui|{
                    ui.small("Recorded outcomes at 20% or less among decisive trials, plus unmatched handoffs. Random targets and missing log events can also explain differences.");
                    for item in &check.diagnoses{
                        if link_button(ui,format!("{} · T{}",item.game,item.turn)).clicked()
                            && let Some(game)=self.records.iter().position(|(name,_)|name==&item.game)
                            && let Some(step)=self.records[game].1.steps.iter().rposition(|v|v.state.turn==item.turn){
                                self.page=2; self.game=game; self.step=step; self.show_move=false;self.sandbox.open(item.wave.unwrap_or(1));
                            }
                        rich(ui,&item.detail);
                    }
                });
            }
            if !check.flags.is_empty() {
                ui.small("No trial reproduced these results or board changes. Cards appearing later may be summons. Select a match to inspect the turn.");
                for flag in &check.flags {
                    if link_button(ui, format!("{} · T{}", flag.game, flag.turn)).clicked()
                        && let Some(game) =
                            self.records.iter().position(|(name, _)| name == &flag.game)
                        && let Some(step) = self.records[game]
                            .1
                            .steps
                            .iter()
                            .rposition(|v| v.state.turn == flag.turn)
                    {
                        self.page = 2;
                        self.game = game;
                        self.step = step;
                        self.show_move = false;
                        self.sandbox.open(flag.wave.unwrap_or(1));
                    }
                    ui.small(&flag.detail);
                }
            }
            ui.collapsing("Why waves were skipped", |ui| {
                for (name, count) in &check.blockers {
                    ui.label(format!("{count} × {}", bobai::combat::blocker_detail(name)));
                }
            });
        });
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.task.is_none(), egui::Button::new("Check recordings"))
                .clicked()
            {
                self.job("validate")
            }
            ui.small("Replays available Power logs in the background.");
        });
        let Some(r) = &self.report else {
            ui.label("Run a check to establish your local baseline.");
            return;
        };
        ui.small(format!(
            "Engine {}   /   {} games   /   {}",
            r.version,
            r.games,
            r.timestamp.get(..19).unwrap_or("").replace('T', " ") + " UTC"
        ));
        box_ui(ui, |ui| {
            tag(ui, "PLAN CHECKS");
            ui.small(format!(
                "{} keep-or-pass comparisons across {} decisions",
                r.pass_trials, r.pass_decisions
            ));
            if !r.pass_examples.is_empty() {
                ui.collapsing("Keep-or-pass examples from recordings",|ui|{
                    ui.small("Hypothetical immediate plays on scouted boards. All three means unchanged, kept and passed. Paired loss rates follow keep / pass order. Actual teammate actions are unknown.");
                    for (_,example) in &r.pass_examples{rich(ui,example);}
                });
            }
            metrics(
                ui,
                &[
                    ("Plans", r.decisions.to_string()),
                    ("Actions", r.actions.to_string()),
                    ("Errors", r.errors.len().to_string()),
                    ("Sales flagged", r.warnings.len().to_string()),
                ],
            );
            ui.small(format!(
                "95th percentile {:.1} ms   ·   slowest {:.1} ms",
                r.p95_us as f64 / 1000.,
                r.max_us as f64 / 1000.
            ));
            ui.small("Checks costs, card locations, targets and action order. A legal plan can still be a weak play.");
            for line in r.errors.iter().chain(&r.warnings).take(10) {
                styled(ui, line, 16., HONEY);
            }
        });
        box_ui(ui, |ui| {
            tag(ui, "BEFORE COMBAT");
            ui.small("Reconstructed at the last recruit decision. Older scouts are tracked separately. Ties excluded. Smaller Brier error is better.");
            if r.recruit.is_empty() {
                ui.label("No qualifying pre-combat forecasts yet.");
            }
            for (mode, c) in &r.recruit {
                rich(ui, format!("{mode} · {}", c.summary()));
                if c.rounds < 50 {
                    ui.small("Small sample · treat these results as preliminary.");
                }
                for (i, (wins, n)) in c.bins.iter().enumerate().filter(|(_, x)| x.1 > 0) {
                    ui.label(format!(
                        "{}–{}% forecast   ·   {wins}/{n} wins",
                        i * 20,
                        i * 20 + 20
                    ));
                }
                if let Some((a, b)) = r.projected.get(mode).zip(r.paired.get(mode))
                    && a.rounds > 0
                {
                    ui.label(format!(
                        "Same {} fights · projected growth {:.3} vs unchanged scout {:.3}",
                        a.rounds,
                        a.squared_error / a.rounds as f64,
                        b.squared_error / b.rounds as f64
                    ));
                }
            }
        });
        box_ui(ui, |ui| {
            tag(ui, "DUOS COMBAT COVERAGE");
            if r.duos > 0 {
                heading(
                    ui,
                    format!("{} of {} observed rounds estimated", r.estimated, r.duos),
                );
                let bar = egui::ProgressBar::new(r.estimated as f32 / r.duos as f32)
                    .fill(AQUA)
                    .desired_height(8.);
                ui.add(bar);
                metrics(
                    ui,
                    &[
                        ("Missing boards", (r.duos - r.complete).to_string()),
                        ("Blocked", (r.complete - r.estimated).to_string()),
                        ("Complete", r.complete.to_string()),
                    ],
                );
                if r.baseline_complete > 0 {
                    ui.small(format!(
                        "Baseline   {} of {} complete recordings estimated",
                        r.baseline_estimated, r.baseline_complete
                    ));
                }
                let mut blockers = r.blockers.iter().collect::<Vec<_>>();
                blockers.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                for (name, n) in blockers {
                    rich(ui, format!("{name}    ·    {n} rounds"));
                }
                ui.small("One round can have multiple blockers. Coverage measures available estimates, not prediction accuracy.");
                ui.separator();
                tag(ui, "DUOS SIMULATION CHECK");
                let cal = &r.calibration;
                if cal.rounds > 0 {
                    let n = cal.rounds as f64;
                    metrics(
                        ui,
                        &[
                            ("Decisive", cal.rounds.to_string()),
                            ("Predicted wins", format!("{:.1}%", 100. * cal.expected / n)),
                            (
                                "Observed wins",
                                format!("{:.1}%", 100. * cal.wins as f64 / n),
                            ),
                            ("Brier error", format!("{:.3}", cal.squared_error / n)),
                        ],
                    );
                } else {
                    ui.label(cal.summary());
                }
                ui.small("Recorded opening boards and order, completed games only. Win odds exclude ties. Unresolved rounds and all-tie forecasts are skipped. Lower Brier error is better (0.25 for a constant 50%).");
                if r.calibration.rounds < 50 {
                    ui.colored_label(HONEY, "Small sample · Treat these results as preliminary.");
                }
                if !r.calibration.surprises.is_empty() {
                    ui.collapsing(
                        format!(
                            "{} outcomes given 20% or less",
                            r.calibration.surprises.len()
                        ),
                        |ui| {
                            for line in &r.calibration.surprises {
                                rich(ui, line);
                            }
                        },
                    );
                }
                ui.collapsing("Rounds without estimates", |ui| {
                    for turn in &r.blocked_turns {
                        rich(ui, turn);
                    }
                    for turn in &r.missing_boards {
                        rich(ui, format!("{turn} · Missing boards"));
                    }
                });
            } else {
                ui.label("No Duos encounters in these logs.");
            }
            if r.solo > 0 {
                rich(
                    ui,
                    format!("Solo   ·   {} of {} estimable", r.solo_estimated, r.solo),
                );
            }
        });
        box_ui(ui, |ui| {
            tag(ui, "CHANGES FROM BASELINE");
            if r.compared == 0 {
                ui.label("No matching baseline decisions yet.");
                return;
            }
            heading(ui, format!("{} opening moves changed", r.first_changed));
            rich(
                ui,
                format!(
                    "{} full plans changed out of {} matched decisions from v{}",
                    r.changed, r.compared, r.baseline_version
                ),
            );
            ui.small(format!("{} added   ·   {} missing", r.added, r.missing));
            ui.collapsing("Inspect changed plans", |ui| {
                for x in &r.examples {
                    ui.separator();
                    rich(ui, x);
                }
            });
        });
    }
    fn data_panel(&mut self, ui: &mut Panel) {
        metrics(
            ui,
            &[
                ("Cards", self.cat.cards.len().to_string()),
                ("Builds", self.cat.builds.len().to_string()),
                ("Matches", self.records.len().to_string()),
                (
                    "Pool minions",
                    self.cat
                        .cards
                        .values()
                        .filter(|d| d.is_pool_minion)
                        .count()
                        .to_string(),
                ),
            ],
        );
        ui.add_space(8.);
        tag(ui, "LOCAL DATA");
        ui.small(self.root.display().to_string());
        ui.horizontal_wrapped(|ui| {
            if ui.button("Import logs").clicked() {
                self.job("import")
            }
            if ui.button("Refresh data").clicked() {
                self.job("refresh")
            }
            if ui.button("Reload history").clicked() {
                self.status = self
                    .reload()
                    .err()
                    .map_or("History reloaded".into(), |e| e.to_string())
            }
        });
        ui.label(
            "Restart BobAI to use refreshed card definitions. Match data stays on this computer.",
        );
        let hide_solo = self.hide_solo();
        if hide_solo {
            // Solo shop samples never affect Duos advice.
        } else if self.cat.turns.fresh() {
            rich(
                ui,
                format!(
                    "Firestone · Solo T1–10 · {} cards · {}",
                    self.cat.turns.cards.len(),
                    self.cat.turns.date
                ),
            );
        } else {
            ui.small(
                "Firestone Solo turn data unavailable or stale. Shop scoring uses local rules.",
            );
        }
        let auto = self.root.join("updates-off");
        let mut enabled = !auto.exists();
        if ui
            .checkbox(&mut enabled, "Check for updates daily at launch")
            .changed()
        {
            let result = if enabled {
                fs::remove_file(auto)
            } else {
                fs::write(auto, [])
            };
            if let Err(e) = result {
                self.status = e.to_string()
            }
        }
        let startup = PathBuf::from(env::var_os("APPDATA").unwrap_or_default())
            .join("Microsoft/Windows/Start Menu/Programs/Startup/BobAI Rust.cmd");
        let script = r#"@start "" "%LOCALAPPDATA%\BobAI\Rust\bobai-overlay.exe" wait-game"#;
        let mut boot = fs::read_to_string(&startup).is_ok_and(|t| t == script);
        if ui
            .checkbox(&mut boot, "Start with Windows and wait for Hearthstone")
            .changed()
        {
            let result = if boot {
                use std::io::Write;
                fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&startup)
                    .and_then(|mut file| file.write_all(script.as_bytes()))
            } else if fs::read_to_string(&startup).is_ok_and(|t| t == script) {
                fs::remove_file(startup)
            } else {
                Ok(())
            };
            if let Err(e) = result {
                self.status = e.to_string()
            }
        }
        if let Ok(diff) = fs::read(self.root.join("pool-changes.json"))
            && let Ok(v) = serde_json::from_slice::<Value>(&diff)
        {
            ui.collapsing("Patch details", |ui| {
                for (key, label) in [
                    ("added", "Added cards"),
                    ("removed", "Removed cards"),
                    ("mechanics", "New mechanics"),
                    ("staleGuides", "Guides with missing core cards"),
                ] {
                    let items = bobai::model::list(&v[key])
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>();
                    rich(
                        ui,
                        format!(
                            "{label} · {}",
                            if items.is_empty() {
                                "None".into()
                            } else {
                                items.join(", ")
                            }
                        ),
                    );
                }
            });
        }
        if let Ok(info) = fs::read_to_string(self.root.join("update-report.txt")) {
            styled(ui, info, 15., HONEY);
        }
        ui.separator();
        tag(ui, "PERSONAL REFRESH HISTORY");
        ui.small("Next recorded shop action after a paid refresh, before leveling, freezing or refreshing again. Unobserved follow-ups excluded.");
        for (mode, groups) in ["Duos", "Solo"]
            .into_iter()
            .zip(self.profile.habits.samples)
        {
            for (label, (buys, n)) in ["Other refreshes", "Dropped below buy price"]
                .into_iter()
                .zip(groups)
            {
                if n > 0 {
                    rich(ui, format!("{mode} · {label} · bought next {buys}/{n}"));
                }
            }
        }
        ui.separator();
        tag(ui, "PERSONAL WIN MODEL");
        ui.label("Trained locally on the last recorded recruit decision of each resolved turn. Each test game uses only earlier games. Lower prediction error is better.");
        for (mode, m) in ["Duos", "Solo"]
            .into_iter()
            .zip(&self.profile.models)
            .filter(|(mode, _)| !hide_solo || *mode == "Duos")
        {
            box_ui(ui, |ui| {
                tag(ui, mode.to_uppercase());
                metrics(
                    ui,
                    &[
                        ("Training", m.n.to_string()),
                        ("Tested", m.tested.to_string()),
                    ],
                );
                if m.tested > 0 {
                    rich(
                        ui,
                        format!(
                            "Brier score   {:.3}     /     average win rate baseline   {:.3}",
                            m.error, m.baseline
                        ),
                    );
                }
                ui.small(if m.tested < 60 {
                    "Collecting data · requires 60 held-out rounds"
                } else if m.error >= m.baseline {
                    "Hidden · did not beat baseline"
                } else {
                    "Active · breaks close calls by up to 0.45 planner points"
                });
            });
        }
    }
}
impl eframe::App for Desk {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if self.shot.is_some()
            && self.page
                == env::var("BOBAI_HOVER_PAGE")
                    .ok()
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(4)
            && let Ok(xy) = env::var("BOBAI_TEST_HOVER")
            && let Some((x, y)) = xy.split_once(',')
            && let (Ok(x), Ok(y)) = (x.parse(), y.parse())
        {
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(x, y)));
        }
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shot.is_none() && ctx.cumulative_pass_nr() == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        for id in self.art.images.collect() {
            self.art.textures.remove(&id);
        }

        if let Ok((v, state, capture)) = self.live.try_recv() {
            self.snapshot = (v, state);
            self.capture = capture;
        }
        self.progress.poll(&self.root);
        if self.page == 7 {
            let stamp = fs::metadata(self.root.join("combat-review.json"))
                .and_then(|m| m.modified())
                .ok();
            if stamp != self.review_stamp
                && let Some(review) = load_combat_review(&self.root)
            {
                self.combat_review = Some(review);
                self.review_stamp = stamp;
            }
        }
        if matches!(self.page, 0 | 7) {
            let stamp = fs::metadata(self.root.join("matches.sqlite3"))
                .and_then(|m| m.modified())
                .ok();
            if stamp.is_some() && stamp != self.history_stamp {
                match self.reload() {
                    Ok(()) => self.history_stamp = stamp,
                    Err(e) => self.status = e.to_string(),
                }
            }
        }
        if let Some(rx) = &self.task
            && let Ok(msg) = rx.try_recv()
        {
            self.task = None;
            self.status = msg;
            self.combat_review = load_combat_review(&self.root);
            self.report = load_report(&self.root);
            if let Err(e) = self.reload() {
                self.status = e.to_string()
            }
        }
        let tracker = tray::status();
        let action = match tracker.as_str() {
            "Tracker off" => "Start tracker",
            "Tracker error" => "Retry tracker",
            "Tracking" => "Pause overlay",
            "Overlay paused" => "Resume overlay",
            _ => "Overlay settings",
        };
        let activate = || {
            if action == "Overlay settings" {
                Some(5)
            } else {
                tray::control();
                None
            }
        };
        let narrow = ctx.screen_rect().width() < 960.;
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(if narrow { 68. } else { 194. })
            .frame(egui::Frame::new().fill(SIDE).inner_margin(14))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("navigation")
                    .show(ui, |ui| {
                        if narrow {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(40., 42.), egui::Sense::hover());
                            brand_icon(ui, r.center(), 40.);
                            for i in ORDER {
                                if nav(ui, i, MENU[i], i == self.page) {
                                    self.page = i;
                                }
                            }
                            ui.separator();
                            if ui
                                .add_sized(
                                    [40., 34.],
                                    egui::Button::new(
                                        Text::new(match action {
                                            "Pause overlay" => "Ⅱ",
                                            "Overlay settings" => "⚙",
                                            _ => "▶",
                                        })
                                        .size(20.)
                                        .color(INK),
                                    )
                                    .fill(HONEY),
                                )
                                .on_hover_text(format!("{tracker} · {action}"))
                                .clicked()
                                && let Some(page) = activate()
                            {
                                self.page = page;
                            }
                            return;
                        }
                        brand(ui);
                        for i in ORDER {
                            if let Some(section) = match i {
                                0 => Some("PLAY"),
                                3 => Some("LIBRARY"),
                                5 => Some("SETTINGS"),
                                _ => None,
                            } {
                                ui.add_space(9.);
                                ui.label(Text::new(format!("   {section}")).size(12.).color(LILAC));
                            }
                            if nav(ui, i, MENU[i], i == self.page) {
                                self.page = i;
                            }
                        }
                        ui.add_space(16.);
                        ui.separator();
                        ui.horizontal(|ui| {
                            let active = tracker == "Tracking";
                            let (r, _) =
                                ui.allocate_exact_size(vec2(12., 12.), egui::Sense::hover());
                            ui.painter().circle_filled(
                                r.center(),
                                4.,
                                if active { AQUA } else { HONEY },
                            );
                            ui.label(
                                Text::new(if tracker == "Sleeping" {
                                    "Sleeping · Auto-wake"
                                } else {
                                    &tracker
                                })
                                .size(14.)
                                .color(MUTED),
                            )
                            .on_hover_text(&self.capture);
                        });
                        if ui
                            .add_sized([ui.available_width(), 38.], primary(action))
                            .clicked()
                            && let Some(page) = activate()
                        {
                            self.page = page;
                        }
                    });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(INK).inner_margin(if narrow{14}else{24}))
            .show(ctx, |ui| {
                if !self.status.is_empty() {
                    ui.label(Text::new(&self.status).color(HONEY));
                }
                let mut area = egui::ScrollArea::vertical().id_salt(self.page);
                if self.shot.is_some()
                    && let Some(y) = env::var("BOBAI_TEST_SCROLL")
                        .ok()
                        .and_then(|v| v.parse().ok())
                {
                    area = area.vertical_scroll_offset(y);
                }
                area.show(ui, |ui| {if self.page!=0 {self.landscape.chapter(ui,self.page);}match self.page {
                        0 => self.overview(ui),
                        1 => {
                            let (v, state) = &self.snapshot;
                            if let Some(s) = state {
                                box_ui(ui,|ui|{
                                    resources(ui,s);
                                    for fight in &v.prior_fights {
                                        styled(ui,fight.title,19.,AQUA);
                                        rich(ui,&fight.matchup);
                                        let [w,t,l]=fight.odds;
                                        metrics(ui,&[("Win",format!("{w}%")),("Tie",format!("{t}%")),("Loss",format!("{l}%"))]);
                                    }
                                    styled(ui,&v.advice.name,23.,HONEY);
                                    rich(ui,&v.advice.detail);
                                    if let Some(a)=v.plan.first(){comparison(ui,&a.comparison);}
                                    for (i,a) in v.plan.iter().enumerate().take(3).skip(1){
                                        styled(ui,format!("{}    {}",i+1,a.text),18.,AQUA);
                                    }
                                    if let Some((_,hint))=v.focus_hint(){styled(ui,hint,16.,HONEY);}
                                });
                                if v.stale_odds && v.odds.is_some(){
                                    ui.colored_label(HONEY,"Odds hidden · scouting is over two turns old");
                                }else if let Some(odds)=v.odds{
                                    box_ui(ui,|ui|{
                                        rich(ui,format!("Estimate · {}",v.matchup));
                                        metrics(ui,&[("Win",format!("{}%",odds[0])),("Tie",format!("{}%",odds[1])),("Loss",format!("{}%",odds[2]))]);
                                    });
                                }
                                ui.collapsing("Board strength and all notes",|ui|{
                                if !v.strength.is_empty(){
                                    rich(ui,&v.strength);
                                    if let Some(pct)=v.share{
                                        ui.add(egui::ProgressBar::new(pct as f32/100.).fill(AQUA).text("Attack + health · You vs scouted opponent"));
                                    }
                                }
                                for (label, detail) in &v.notes {
                                    rich(ui,format!("{label}   ·   {detail}"));
                                }
                                if let Some(pace)=bobai::coach::pace(s,&self.records){
                                    rich(ui,pace).on_hover_text("Compared with the last logged recruit decision in each prior game. Raw stats exclude effects and partner boards.");
                                }
                                if let Some(p) =
                                    self.profile.models[usize::from(s.mode != "duos")].estimate(s)
                                {
                                    rich(ui,format!(
                                        "Historical board model · {:.0}% win estimate",
                                        100. * p
                                    ));
                                }
                                });
                                self.art.cards(ui,"OFFERS",&s.choices);
                                self.art.cards(ui,"SHOP",&s.shop);
                                self.art.cards(ui,"BOARD",&s.board);
                                self.art.cards(ui,"HAND",&s.hand);
                                companions_ui(ui,&self.cat,s);
                                outlook_ui(ui,s.shop.iter().filter_map(|c|{
                                    let b=v.badges.iter().find(|b|b.zone==0 && b.slot==c.zone_position)?;
                                    Some((c.name.clone(),b.outlook.clone()?))
                                }));
                                if !v.passes.is_empty(){
                                    box_ui(ui,|ui|{
                                        tag(ui,"KEEP OR PASS   /   TEAM WIN CHANCE");
                                        if v.passes.iter().all(|p|p.close()){ui.label("No clear combat edge. Passing costs 1g extra.");}
                                        for r in &v.passes{
                                            if let Some(c)=s.shop.get(r.shop){
                                                rich(ui,format!("#{} {}  ·  {}",r.shop+1,c.name,r.summary()));
                                                rich(ui,r.detail(c.cost));
                                            }
                                        }
                                        ui.small("400 trials each · Assumes portal and immediate play on recently seen boards. Excludes Battlecries, sale triggers and future scaling. Small gaps can be noise.");
                                    });
                                }

                            } else {
                                box_ui(ui,|ui|{
                                    tag(ui,"STANDBY");
                                    heading(ui,"Waiting for a Solo or Duos game");
                                    ui.label("Your resources, next move and board will appear here when a match starts.");
                                });
                                if let Some((name,tape))=self.records.first()
                                   && let Some((i,step))=tape.steps.iter().enumerate().rev().find(|(_,s)|!s.state.board.is_empty()){
                                    ui.add_space(8.);
                                    heading(ui,"Last recorded board");
                                    rich(ui,name);
                                    self.art.cards(ui,&format!("Turn {}",step.state.turn),&step.state.board);
                                    if ui.add(primary("Review this turn")).clicked(){self.game=0;self.step=i;self.page=2;}
                                }else if ui.button("Browse recorded games").clicked(){self.page=2;}
                            }
                        }
                        2 => self.replay(ui),
                        3 => self.browse(ui),
                        4 => self.strategy(ui),
                        5 => self.layout(ui),
                        6 => self.data_panel(ui),
                        8 => self.simulator_page(ui),
                        9 => self.duos_link(ui),
                        _ => self.validation(ui),
                    }});
            });
        card_preview(ctx, &self.cat, &mut self.art);
        if let Some(folder) = &self.shot {
            if !self.progress.busy()
                && !self.simulator.busy()
                && (self.art.images.pending.is_empty() || env::var_os("BOBAI_WAIT_ART").is_none())
            {
                self.frames += 1;
            } else {
                self.frames = 0;
            }
            if self.frames
                == if env::var_os("BOBAI_TEST_HOVER").is_some() {
                    16
                } else {
                    4
                }
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let mut close = false;
            ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::Screenshot { image, .. } = event {
                        let rgba = image
                            .pixels
                            .iter()
                            .flat_map(|p| p.to_array())
                            .collect::<Vec<_>>();
                        let _ = image::save_buffer(
                            folder.join(format!("centre-{}.png", self.page)),
                            &rgba,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        );
                        self.frames = 0;
                        if self.page + 1 == MENU.len() {
                            close = true
                        } else {
                            self.page += 1
                        }
                    }
                }
            });
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            }
            ctx.request_repaint();
        }
    }
}
