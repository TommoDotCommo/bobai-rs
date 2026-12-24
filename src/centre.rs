//! Native control centre. Rendering stays independent of log parsing and network work.
use super::*;
#[path = "brass.rs"]
mod brass;
#[path = "drill_page.rs"]
mod drill_page;
#[path = "flags_page.rs"]
mod flags_page;
#[path = "notes_page.rs"]
mod notes_page;
#[path = "overlay_page.rs"]
mod overlay_page;
#[path = "practice_page.rs"]
mod practice_page;
#[path = "progress.rs"]
mod progress;
#[path = "replay.rs"]
mod replay;
#[path = "shell.rs"]
mod shell;
#[path = "simulator.rs"]
mod simulator;
#[path = "stages.rs"]
mod stages;
#[path = "tavern.rs"]
mod tavern;
#[path = "token.rs"]
mod token;
#[path = "updating.rs"]
mod updating;
#[path = "centre_ui.rs"]
mod widgets;
use brass::*;
use eframe::egui::{self, Color32 as Color, RichText as Text, Ui as Panel, vec2};
use mechabob::{
    coach::Tape,
    history::{Finish, History},
    second::Second,
};
use progress::section;
use shell::{
    BUILDS, CARDS, CHECKS, DATA, DRILLS, FLAGS, HOME, LINK, LIVE, MENU, NOTES, OVERLAY, REPLAY,
    SIMULATOR, TABLE, menu_width,
};
use std::os::windows::process::CommandExt;
use tavern::*;
use token::*;
use widgets::*;
/// The overlay names a page in this file and then opens the Control Centre.
pub(super) const DOOR: &str = "open-page.txt";
/// Good results: a win, a tick, a match with the right answer.
const AQUA: Color = Color::from_rgb(112, 226, 188);
/// The light behind MechaBob's lenses. Whatever has this colour, he says.
const SPARK: Color = Color::from_rgb(98, 202, 255);
/// Brass: controls, the chosen entry and golden cards.
const HONEY: Color = Color::from_rgb(246, 194, 92);
/// The night outside, behind every page.
const INK: Color = Color::from_rgb(13, 19, 33);
/// Iron plates on it.
const SURFACE: Color = Color::from_rgb(25, 35, 55);
fn tag(ui: &mut Panel, s: impl Into<String>) {
    ui.label(Text::new(s).size(14.).color(MUTED));
}
/// A row whose text and buttons share one center line.
fn bar<R>(ui: &mut Panel, add: impl FnOnce(&mut Panel) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 36.;
        ui.horizontal(add).inner
    })
    .inner
}
fn bar_wrapped<R>(ui: &mut Panel, add: impl FnOnce(&mut Panel) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 36.;
        ui.horizontal_wrapped(add).inner
    })
    .inner
}
fn heading(ui: &mut Panel, s: impl Into<String>) {
    ui.label(Text::new(s).font(display(19.)).color(CREAM));
}
fn box_ui(ui: &mut Panel, add: impl FnOnce(&mut Panel)) {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(8)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
    ui.add_space(8.);
}
/// Things that belong together, held together by space alone.
fn group(ui: &mut Panel, add: impl FnOnce(&mut Panel)) {
    ui.scope(add);
    ui.add_space(20.);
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
            let im = self.images.read_on(id, 290, 460, CLEAR)?;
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
    fn draw(&mut self, ui: &mut Panel, id: &str, size: f32) {
        if let Some(t) = self.texture(ui.ctx(), id) {
            let image = ui.add(
                egui::Image::new(t).fit_to_exact_size(t.size_vec2() * (size / t.size_vec2().x)),
            );
            inspect(&image, id);
        }
    }
    fn cards(&mut self, ui: &mut Panel, title: &str, cards: &[Card]) {
        if !cards.is_empty() {
            tag(ui, title);
            self.row(ui, "", "", cards, |_| None);
        }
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
    fn load_move(&mut self, game: usize, r: &mechabob::coach::PositionReview) {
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
        team: &[mechabob::log::Seen; 4],
        cat: &Catalog,
        art: &mut Art,
        key: (usize, i32),
    ) {
        use mechabob::combat;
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
                let count = |b: &[Card]| mechabob::strategy::exposed(b, c).len();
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

fn minion<'a>(cat: &'a Catalog, name: &str) -> Option<&'a mechabob::model::Def> {
    cat.cards
        .values()
        .find(|d| d.is_pool_minion && d.name == name)
}
fn outlook_ui(ui: &mut Panel, rows: impl Iterator<Item = (String, mechabob::view::Outlook)>) {
    let mut rows = rows.peekable();
    if rows.peek().is_none() {
        return;
    }
    section(ui, "Shop · Now and later", |ui| {
        for (name, info) in rows {
            rich(
                ui,
                format!("{name}   ·   Now {}   ·   Later {}", info.now, info.later),
            );
            rich(ui, info.reason);
        }
        ui.small("T Taunt · S Divine Shield · R Reborn · V Venomous or Poisonous · W Windfury. A question mark means scaling is unknown.");
    });
}
fn companions_ui(ui: &mut Panel, cat: &Catalog, s: &mechabob::model::State) {
    let samples = s
        .shop
        .iter()
        .filter_map(|c| cat.turns.purchase(s, c).map(|(sample, w)| (c, sample, w)))
        .collect::<Vec<_>>();
    if !samples.is_empty() {
        box_ui(ui, |ui| {
            tag(
                ui,
                format!("Firestone · Solo turn {} · Top 10% rating", s.turn),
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
        tag(ui, "Winning boards like yours");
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
fn score_ui(ui: &mut Panel, card: &mechabob::scorecard::Scorecard) -> Option<usize> {
    let mut jump = None;
    group(ui, |ui| {
        tag(ui, "Combat results against your earlier games");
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
    updating: updating::Updating,
    simulator: simulator::Simulator,
    /// How far the first page is scrolled. The painting follows.
    scroll: f32,
    positions: HashMap<usize, Vec<mechabob::coach::PositionReview>>,
    show_move: bool,
    sandbox: stages::Sandbox,
    profile: mechabob::endgame::Profile,
    lab: Lab,
    cat: Arc<Catalog>,
    root: PathBuf,
    settings: Settings,
    art: Art,
    games: Vec<Finish>,
    records: Vec<(String, Tape)>,
    /// Where each of these matches was recorded.
    origins: Vec<(String, String)>,
    logs: PathBuf,
    /// The log of the chosen match, looked up once.
    kept: Option<(usize, Option<PathBuf>)>,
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
    task: Option<(&'static str, mpsc::Receiver<String>)>,
    shell: shell::Shell,
    pad: notes_page::Pad,
    flags: flags_page::Flags,
    drill: drill_page::Drill,
    table: practice_page::Table,
    /// Started with the first question.
    thinker: Option<mechabob::second::Thinker>,
    /// Open section of the replay page.
    tab: usize,
    status: String,
    combat_review: Option<mechabob::combat_review::Review>,
    report: Option<mechabob::validation::Report>,
    shot: Option<PathBuf>,
    /// Input for offline previews, last event first.
    script: Vec<Option<egui::Event>>,
    frames: usize,
}
fn load_combat_review(root: &Path) -> Option<mechabob::combat_review::Review> {
    serde_json::from_slice(&fs::read(root.join("combat-review.json")).ok()?).ok()
}
fn load_report(root: &Path) -> Option<mechabob::validation::Report> {
    serde_json::from_slice(&fs::read(root.join("validation.json")).ok()?).ok()
}
pub fn open(cat: Catalog, root: &Path, logs: PathBuf) -> Result<()> {
    let cat = Arc::new(cat);
    let db = History::open(root)?;
    let games = db.recent()?;
    let records = db.recordings()?;
    let origins = db.origins()?;
    let folder = logs.clone();
    let profile = mechabob::endgame::Profile::learn(&records);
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
                                live_profile = mechabob::endgame::Profile::learn(&records);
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
                let mut v = mechabob::view::live_view(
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
    let settings = Settings::load(&root.with_file_name("overlay-rust.json"));
    let app = Desk {
        shell: shell::Shell::new(&settings),
        pad: notes_page::Pad::new(root),
        flags: flags_page::Flags::new(root),
        drill: drill_page::Drill::new(root),
        table: Default::default(),
        thinker: None,
        tab: 0,
        progress: progress::Progress::new(root, &games),
        updating: updating::Updating::new(root),
        simulator: Default::default(),
        scroll: 0.,
        positions: HashMap::new(),
        show_move: false,
        sandbox: Default::default(),
        profile,
        lab: Lab::default(),
        settings,
        cat,
        root: root.into(),
        games,
        records,
        origins,
        logs: folder,
        kept: None,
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
        script: script(),
        frames: 0,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Empty on purpose: dress_centre sets one drawn for each size.
            .with_icon(egui::IconData::default())
            .with_inner_size(if preview && env::var_os("BOBAI_TEST_SMALL").is_some() {
                [800., 560.]
            } else {
                [1280., 900.]
            })
            .with_min_inner_size([800., 540.]),
        ..Default::default()
    };
    let shown = eframe::run_native(
        tray::CENTRE,
        options,
        Box::new(move |cc| {
            tray::dress_centre();
            fonts(&cc.egui_ctx);
            init(&cc.egui_ctx, &app.cat);
            let mut style = (*cc.egui_ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.window_fill = INK;
            style.visuals.popup_shadow.color = Color::from_black_alpha(130);
            style.animation_time = 0.12;
            style.visuals.extreme_bg_color = Color::from_rgb(8, 12, 23);
            style.visuals.widgets.noninteractive.bg_stroke.color = EDGE_LINE;
            for w in [
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
            ] {
                w.corner_radius = egui::CornerRadius::same(6);
                w.bg_fill = SURFACE;
                w.bg_stroke.color = EDGE_LINE;
            }
            // Keep empty checkboxes visible on panels.
            style.visuals.widgets.inactive.bg_fill = Color::from_rgb(64, 82, 112);
            style.visuals.widgets.hovered.weak_bg_fill = Color::from_rgb(56, 73, 102);
            style.visuals.widgets.hovered.bg_stroke.color = MUTED;
            style.visuals.widgets.active.weak_bg_fill = Color::from_rgb(68, 87, 118);
            style.visuals.selection.stroke.color = HONEY;

            style.visuals.panel_fill = INK;
            style.visuals.selection.bg_fill = Color::from_rgb(96, 66, 40);
            style.visuals.widgets.noninteractive.fg_stroke.color = Color::from_rgb(224, 229, 238);
            style.visuals.widgets.inactive.fg_stroke.color = CREAM;
            style.visuals.widgets.inactive.weak_bg_fill = LIFT;
            style.visuals.widgets.inactive.bg_stroke =
                egui::Stroke::new(1.0_f32, COPPER.gamma_multiply(0.6));
            style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, HONEY);
            style
                .text_styles
                .insert(egui::TextStyle::Button, display(15.));
            style.spacing.item_spacing = vec2(10., 7.);
            style.spacing.button_padding = vec2(12., 5.);
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(14.));
            cc.egui_ctx.set_style(style);
            Ok(Box::new(app))
        }),
    );
    updating::finish();
    shown.map_err(|e| anyhow::anyhow!(e.to_string()))
}
fn comparison(ui: &mut Panel, c: &mechabob::decision::Comparison) {
    if c.choices.is_empty() {
        return;
    }
    ui.label(Text::new(c.headline().replace('→', "on")).color(MUTED));
    ui.collapsing("Compare plans",|ui|{
        ui.small("Points relative to the leading plan. Stats are the modeled change in attack + health before combat. Unknown effects and future shops can change the result.");
        for x in &c.choices {
            styled(ui,&x.text,17.,CREAM);
            // Timewarped baskets buy cards only, so gold and stat changes say nothing.
            rich(ui,if x.sequence.is_empty() {format!("{:+.1} pts",x.points)} else {format!("{:+.1} pts   ·   {}g left   ·   {:+} stats",x.points,x.gold_left,x.board_delta)});
            if x.sequence.len()>1 {rich(ui,format!("Then {}",x.sequence[1..].join(" / ")));}
            rich(ui,&x.reason);
        }
    });
}
impl Desk {
    /// Pages that open on the painting: the first one, and Live before a game.
    fn scenic(&self) -> bool {
        self.page == HOME || self.page == LIVE && self.snapshot.1.is_none()
    }
    /// What looking ahead says about this plan. Answers arrive a little later.
    fn second(
        &mut self,
        ctx: &egui::Context,
        s: &State,
        ally: &[Card],
        plan: &[mechabob::planner::Action],
    ) -> Option<Second> {
        let thinker = self.thinker.get_or_insert_with(|| {
            let ctx = ctx.clone();
            mechabob::second::Thinker::new(self.cat.clone(), move || ctx.request_repaint())
        });
        thinker.ask(s, ally, plan)
    }
    /// Opens the page the overlay asked for.
    fn enter(&mut self, ctx: &egui::Context) {
        let door = self.root.join(DOOR);
        let Ok(name) = fs::read_to_string(&door) else {
            return;
        };
        if fs::remove_file(door).is_err() {
            return;
        }
        if name.trim() == "replay" {
            if let Err(e) = self.reload() {
                self.status = e.to_string();
            }
            self.page = REPLAY;
            self.tab = 0;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }
    fn reload(&mut self) -> Result<()> {
        let db = History::open(&self.root)?;
        self.games = db.recent()?;
        self.records = db.recordings()?;
        self.origins = db.origins()?;
        self.kept = None;
        self.positions.clear();
        self.progress.reload(&self.root, &self.games);
        self.sandbox = Default::default();
        self.show_move = false;
        self.profile = mechabob::endgame::Profile::learn(&self.records);
        self.lab = Lab::default();
        self.drill.reload();
        self.flags.reload();
        self.step = 0;
        self.game = 0;
        self.art.textures.clear();
        self.art.images.cache.clear();
        Ok(())
    }
    /// The log of the chosen match, while Hearthstone still keeps it.
    fn log_kept(&mut self) -> bool {
        if self.kept.as_ref().is_none_or(|k| k.0 != self.game) {
            let origin = self.origins.get(self.game);
            let path = origin.and_then(|o| mechabob::rehearsal::kept(&self.logs, &o.0));
            self.kept = Some((self.game, path));
        }
        self.kept.as_ref().is_some_and(|k| k.1.is_some())
    }
    /// Opens the chosen match at the turn on the page.
    fn rehearse_match(&mut self) {
        let path = self.kept.as_ref().and_then(|k| k.1.clone());
        let started = self.origins.get(self.game).map(|o| o.1.clone());
        let (Some(path), Some(started)) = (path, started) else {
            return;
        };
        let steps = &self.records[self.game].1.steps;
        let turn = steps.get(self.step).map_or(0, |x| x.state.turn);
        self.rehearse(&[path.as_ref(), started.as_ref(), turn.to_string().as_ref()]);
    }
    /// Opens the last game that Hearthstone has a log of.
    fn rehearse_last(&mut self) {
        let logs = self.logs.clone();
        self.rehearse(&[logs.as_ref()]);
    }
    fn rehearse(&mut self, what: &[&std::ffi::OsStr]) {
        let args = [&["rehearse".as_ref()], what].concat();
        self.status = match launch_with(&args) {
            Ok(()) => "Opening the rehearsal…".into(),
            Err(e) => format!("Could not open the rehearsal · {e}"),
        };
    }
    fn job(&mut self, cmd: &'static str) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.task = Some((cmd, rx));
        thread::spawn(move || {
            let result = env::current_exe().and_then(|p| {
                std::process::Command::new(p.with_file_name("mechabob.exe"))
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
        self.home(ui);
        if let Ok(error) = fs::read_to_string(self.root.join("recovery-error.txt"))
            && !error.is_empty()
        {
            ui.colored_label(ROSE, error);
        }
        ui.add_space(10.);
        if !self.records.is_empty() {
            section(ui, "Who was right? You or MechaBob", |ui| {
                self.who_was_right(ui)
            });
            section(ui, "Coaching, positioning and gold use", |ui| {
                self.coaching(ui)
            });
        }
        if self.games.is_empty() {
            return;
        }
        section(ui, "Hero and build performance", |ui| {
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
                    tag(
                        ui,
                        format!(
                            "{} · {}",
                            if mode == "duos" { "Duos" } else { "Solo" },
                            if kind == "Hero" { "Heroes" } else { "Builds" }
                        ),
                    );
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
                self.page = REPLAY;
            }
            if self.profile.complete > 0 {
                group(ui, |ui| {
                    tag(
                        ui,
                        format!(
                            "Duos · Turn 9 and later · {} complete fights",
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
                            self.page = REPLAY;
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
                group(ui, |ui| {
                    tag(ui, "Positioning that simulated better");
                    if link_button(ui, &r.label).clicked() {
                        self.game = 0;
                        self.step = r.step;
                        self.page = REPLAY;
                        self.lab.load_move(0, r);
                        self.show_move = true;
                        self.tab = 1;
                    }
                    ui.small(
                    "Recorded opening boards · 600 trials per order. Select to inspect the move.",
                );
                });
            }
            let highlights = tape.highlights();
            if !highlights.is_empty() {
                group(ui, |ui| {
                    tag(ui, "Latest replay · Decisions to review");
                    ui.small("Reconstructed buys before lost fights. The outcome with a different play is unknown.");
                    for h in highlights {
                        if link_button(ui, &h.title).clicked() {
                            self.game = 0;
                            self.step = h.index;
                            self.page = REPLAY;
                        }
                        rich(ui, &h.detail);
                    }
                });
            }
            let turns = tape.economy();
            if let Some(t) = turns.iter().max_by_key(|t| t.gold).filter(|t| t.gold > 0) {
                group(ui, |ui| {
                    tag(ui, "Latest replay · Refreshes");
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
                        self.page = REPLAY;
                    }
                });
            }
        }
    }
    fn browse(&mut self, ui: &mut Panel) {
        let hide_solo = self.hide_solo();
        let before = (self.category, self.tier, self.tribe.clone());
        let mut typed = false;
        let field = (ui.available_width() - 556.).clamp(130., 270.);
        bar_wrapped(ui, |ui| {
            typed = ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Name, tribe or card text")
                        .margin(egui::Margin::symmetric(10, 7))
                        .desired_width(field),
                )
                .changed();
            for (i, k) in ["All", "Minions", "Spells", "Heroes"].iter().enumerate() {
                if ui.selectable_value(&mut self.category, i, *k).changed() {
                    self.tier = 0;
                    self.tribe.clear();
                }
            }
            if self.category != 3 {
                egui::ComboBox::from_id_salt("tier")
                    .width(96.)
                    .selected_text(if self.tier == 0 {
                        "Any tier".into()
                    } else {
                        format!("Tier {}", self.tier)
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.tier, 0, "Any tier");
                        for i in 1..=7 {
                            ui.selectable_value(&mut self.tier, i, format!("Tier {i}"));
                        }
                    });
            }
            if self.category < 2 {
                let tribes = self
                    .cat
                    .cards
                    .values()
                    .filter(|d| d.is_pool_minion)
                    .flat_map(|d| d.tribes.iter())
                    .collect::<std::collections::BTreeSet<_>>();
                let shown = if self.tribe.is_empty() {
                    "Any tribe"
                } else {
                    &self.tribe
                };
                egui::ComboBox::from_id_salt("tribe")
                    .width(120.)
                    .height(420.)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.tribe, String::new(), "Any tribe");
                        for t in tribes {
                            ui.selectable_value(&mut self.tribe, t.clone(), t);
                        }
                    });
            }
            if (!self.search.is_empty() || self.tier > 0 || !self.tribe.is_empty())
                && ui.button("Clear").clicked()
            {
                self.search.clear();
                self.tier = 0;
                self.tribe.clear();
                typed = true;
            }
        });
        if typed || before != (self.category, self.tier, self.tribe.clone()) {
            self.card = 0;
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
        ui.small(format!(
            "{} {}",
            cards.len(),
            if cards.len() == 1 { "card" } else { "cards" }
        ));
        let area = ui.available_rect_before_wrap();
        let split = area.right() - (area.width() * 0.38).clamp(270., 380.);
        let left = egui::Rect::from_min_max(area.min, egui::pos2(split - 14., area.bottom()));
        let right = egui::Rect::from_min_max(egui::pos2(split, area.top()), area.max);
        ui.advance_cursor_after_rect(area);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            self.art.gallery(
                ui,
                &cards,
                &mut self.card,
                (
                    "catalog",
                    self.category,
                    self.tier,
                    &self.search,
                    &self.tribe,
                ),
            );
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("card detail", self.card))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 12.);
            if let Some(d) = cards.get(self.card) {
                {
                    // The card lies on the table, large enough to read.
                    let hero = d.card_type == "HERO";
                    let w = (ui.available_width() - 60.).min(226.);
                    let (r, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), w * PRINTED + 40.),
                        egui::Sense::hover(),
                    );
                    mat(ui.painter(), r);
                    if hero {
                        let at = egui::Rect::from_center_size(r.center(), vec2(w * 0.96, w * 1.2));
                        self.art.frame(ui, &d.card_id, at, true, Look::default());
                    } else {
                        let at = egui::Rect::from_center_size(r.center(), vec2(w, w * PRINTED));
                        self.art.printed(ui, &d.card_id, at);
                    }
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        let r = ui.label(Text::new(&d.name).font(display(24.)).color(CREAM));
                        inspect(&r, &d.card_id);
                    });
                    ui.horizontal(|ui| {
                        def_stats(ui, d);
                        let kind = match d.card_type.as_str() {
                            "HERO" => "Hero",
                            "MINION" => "Minion",
                            _ => "Tavern spell",
                        };
                        let tribes = d.tribes.join(", ");
                        tag(ui, if tribes.is_empty() { kind } else { &tribes });
                    });
                    rich(ui,&d.text);
                    for link in self.cat.previews(&d.card_id).iter().skip(1){
                        let other=link.card;
                        if link.label=="Hero power"{continue;}
                        ui.separator();
                        ui.horizontal_top(|ui|{
                            self.art.draw(ui,&other.card_id,82.);
                            ui.vertical(|ui|{
                                tag(ui,link.label);
                                let r=ui.label(Text::new(&other.name).size(17.).color(CREAM));inspect(&r,&other.card_id);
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
                }
            }
                });
        });
    }
    fn strategy(&mut self, ui: &mut Panel) {
        let cat = self.cat.clone();
        let pin = load_pin(&self.root, &cat);
        let mut save = None;
        let area = ui.available_rect_before_wrap();
        let split = area.left() + (area.width() * 0.3).clamp(200., 290.);
        let left = egui::Rect::from_min_max(area.min, egui::pos2(split, area.bottom()));
        let right = egui::Rect::from_min_max(egui::pos2(split + 16., area.top()), area.max);
        ui.advance_cursor_after_rect(area);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.build_filter)
                    .hint_text("Build, tribe or card")
                    .margin(egui::Margin::symmetric(10, 7))
                    .desired_width(f32::INFINITY),
            );
            let q = self.build_filter.trim().to_lowercase();
            let choices = cat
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
                ui.label(Text::new("No matching builds").color(MUTED));
                return;
            };
            if !choices.iter().any(|(i, _)| *i == self.build) {
                self.build = first;
            }
            egui::ScrollArea::vertical()
                .id_salt("builds")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    for (i, b) in choices {
                        let selected = self.build == i;
                        let (r, res) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 6., 46.),
                            egui::Sense::click(),
                        );
                        if selected && std::mem::take(&mut self.shell.reveal) {
                            ui.scroll_to_rect(r, Some(egui::Align::Center));
                        }
                        if selected || res.hovered() {
                            ui.painter().rect_filled(
                                r,
                                8.,
                                if selected {
                                    Color::from_rgb(74, 52, 36)
                                } else {
                                    SURFACE
                                },
                            );
                        }
                        if let Some(d) = b.engines.iter().find_map(|n| minion(&cat, n)) {
                            let at = egui::pos2(r.left() + 26., r.center().y);
                            self.art.medal(ui, &d.card_id, at, vec2(17., 21.), selected);
                        }
                        let pinned = pin.as_ref() == Some(&b.name);
                        let font = egui::FontId::proportional(15.5);
                        let room = r.width() - 60. - if pinned { 50. } else { 0. };
                        ui.painter().text(
                            egui::pos2(r.left() + 50., r.center().y),
                            egui::Align2::LEFT_CENTER,
                            fit(ui, &b.name, font.clone(), room),
                            font,
                            CREAM,
                        );
                        if pinned {
                            ui.painter().text(
                                egui::pos2(r.right() - 10., r.center().y),
                                egui::Align2::RIGHT_CENTER,
                                "Pinned",
                                egui::FontId::proportional(13.),
                                HONEY,
                            );
                        }
                        if res
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.build = i;
                        }
                    }
                });
        });
        let Some(b) = cat.builds.get(self.build) else {
            return;
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("build", self.build))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 12.);
                    {
                        bar(ui, |ui| {
                            ui.label(Text::new(&b.name).font(display(29.)).color(CREAM));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if pin.as_ref() == Some(&b.name) {
                                        if ui.button("Unpin").clicked() {
                                            save = Some(None);
                                        }
                                    } else if ui.add(primary("Pin to overlay")).clicked() {
                                        save = Some(Some(b.name.clone()));
                                    }
                                },
                            );
                        });
                        rich(ui, &b.tactic);
                        if let Some((grade, names)) = self.cat.guides.get(&b.guide) {
                            styled(
                                ui,
                                format!("Firestone rates it {grade} · {}", names.join(", ")),
                                15.,
                                MUTED,
                            );
                        }
                    }
                    ui.add_space(4.);
                    // The cards as they would stand on your board.
                    let cards = |list: &[String]| {
                        list.iter()
                            .filter_map(|n| minion(&cat, n))
                            .map(|d| mechabob::board_code::fresh(d, false))
                            .collect::<Vec<_>>()
                    };
                    let (keys, support) = (cards(&b.engines), cards(&b.support));
                    self.art.rows(
                        ui,
                        &[("Key cards", "", &keys), ("Support", "", &support)],
                        98.,
                        |_| None,
                    );
                    ui.small("Pin a build and MechaBob marks its key cards in gold and its support cards in silver while you play.");
                    ui.add_space(8.);
                    for (label, color, list) in
                        [("Key cards", HONEY, &b.engines), ("Support", SILVER, &b.support)]
                    {
                        if list.is_empty() {
                            continue;
                        }
                        ui.label(Text::new(label).font(display(18.)).color(color));
                        let cols = if ui.available_width() > 560. { 2 } else { 1 };
                        for row in list.chunks(cols) {
                            ui.columns(cols, |uis| {
                                for (ui, name) in uis.iter_mut().zip(row) {
                                    self.build_card(ui, name);
                                }
                            });
                        }
                        ui.add_space(6.);
                    }
                });
        });
        if let Some(name) = save {
            self.status = match save_pin(&self.root, name.as_deref()) {
                Ok(()) => name.map_or("Build unpinned".into(), |n| {
                    format!("{n} is pinned to the overlay")
                }),
                Err(e) => e.to_string(),
            };
        }
    }
    fn build_card(&mut self, ui: &mut Panel, name: &str) {
        let Some(d) = minion(&self.cat, name).cloned() else {
            ui.label(name);
            ui.small("Not in the current card pool");
            return;
        };
        let place = self
            .snapshot
            .1
            .as_ref()
            .filter(|s| matches!(s.phase.as_str(), "recruit" | "pick"))
            .map(|s| build_locations(s, name))
            .unwrap_or_default();
        ui.horizontal_top(|ui| {
            let (r, res) = ui.allocate_exact_size(vec2(52., 62.), egui::Sense::hover());
            self.art
                .medal(ui, &d.card_id, r.center(), vec2(24., 29.), false);
            inspect(&res, &d.card_id);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                styled(ui, name, 16.5, CREAM);
                if !place.is_empty() {
                    styled(ui, place, 14.5, SPARK);
                }
                styled(ui, &d.text, 14.5, MUTED);
            });
        });
        ui.add_space(6.);
    }
    /// Card data and the accuracy checks share one menu entry.
    fn data_tabs(&mut self, ui: &mut Panel) {
        let now = usize::from(self.page == CHECKS);
        if let Some(i) = tabs(ui, &["Card data and history", "Accuracy checks"], now) {
            self.page = [DATA, CHECKS][i];
        }
    }
    fn validation(&mut self, ui: &mut Panel) {
        group(ui, |ui| {
            bar_wrapped(ui, |ui| {
                heading(ui, "Combat replay check");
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
                ui.colored_label(ROSE, format!("The last check failed: {err}"));
            }
            let Some(check) = &self.combat_review else {
                ui.small("Compare simulated outcomes with saved matches, including games without Power logs.");
                return;
            };
            ui.small(format!(
                "Last checked with v{} on {} games. {} handoffs were inferred.",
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
                        format!("{} cases that used to reproduce now fail", reg.regressed),
                    );
                }
                ui.collapsing(format!("Saved cases: {} of {} reproduced",reg.passed,reg.cases.len()),|ui|{
                    ui.small("A case passes when at least one trial matches the observed result or handoff. Missing inputs are tracked separately.");
                    for line in &reg.cases { rich(ui,line); }
                });
            }
            if check.stalemates > 0 {
                ui.small(format!(
                    "{} handoff{} fit a stalemate with one partner left.",
                    check.stalemates,
                    if check.stalemates == 1 { "" } else { "s" }
                ));
            }
            if !check.diagnoses.is_empty() {
                egui::CollapsingHeader::new(format!("Unusual results ({})",check.diagnoses.len())).default_open(true).show(ui,|ui|{
                    ui.small("Recorded outcomes at 20% or less among decisive trials, plus unmatched handoffs. Random targets and missing log events can also explain differences.");
                    for item in &check.diagnoses{
                        if link_button(ui,format!("{}, turn {}",match_title(&item.game),item.turn)).clicked()
                            && let Some(game)=self.records.iter().position(|(name,_)|name==&item.game)
                            && let Some(step)=self.records[game].1.steps.iter().rposition(|v|v.state.turn==item.turn){
                                self.page=REPLAY;self.tab=1; self.game=game; self.step=step; self.show_move=false;self.sandbox.open(item.wave.unwrap_or(1));
                            }
                        rich(ui,&item.detail);
                    }
                });
            }
            if !check.flags.is_empty() {
                ui.small("No trial reproduced these results or board changes. Cards appearing later may be summons. Select a match to inspect the turn.");
                for flag in &check.flags {
                    if link_button(
                        ui,
                        format!("{}, turn {}", match_title(&flag.game), flag.turn),
                    )
                    .clicked()
                        && let Some(game) =
                            self.records.iter().position(|(name, _)| name == &flag.game)
                        && let Some(step) = self.records[game]
                            .1
                            .steps
                            .iter()
                            .rposition(|v| v.state.turn == flag.turn)
                    {
                        self.page = REPLAY;
                        self.tab = 1;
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
                    ui.label(format!(
                        "{count} × {}",
                        mechabob::combat::blocker_detail(name)
                    ));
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
            "Engine {}, {} games, {}",
            r.version,
            r.games,
            r.timestamp.get(..19).unwrap_or("").replace('T', " ") + " UTC"
        ));
        group(ui, |ui| {
            heading(ui, "Plan checks");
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
                "95 of 100 plans took under {:.1} ms. The slowest took {:.1} ms.",
                r.p95_us as f64 / 1000.,
                r.max_us as f64 / 1000.
            ));
            ui.small("Checks costs, card locations, targets and action order. A legal plan can still be a weak play.");
            for line in r.errors.iter().chain(&r.warnings).take(10) {
                styled(ui, line, 16., HONEY);
            }
        });
        group(ui, |ui| {
            heading(ui, "Before combat");
            ui.small("Reconstructed at the last recruit decision. Older scouts are tracked separately. Ties excluded. Smaller Brier error is better.");
            if r.recruit.is_empty() {
                ui.label("No qualifying pre-combat forecasts yet.");
            }
            for (mode, c) in &r.recruit {
                rich(ui, format!("{mode} · {}", c.summary()));
                if c.rounds < 50 {
                    ui.small("A small sample, so treat these results as preliminary.");
                }
                for (i, (wins, n)) in c.bins.iter().enumerate().filter(|(_, x)| x.1 > 0) {
                    ui.label(format!(
                        "Forecast {}–{}%: won {wins} of {n}",
                        i * 20,
                        i * 20 + 20
                    ));
                }
                if let Some((a, b)) = r.projected.get(mode).zip(r.paired.get(mode))
                    && a.rounds > 0
                {
                    ui.label(format!(
                        "The same {} fights: error {:.3} with projected growth, {:.3} without",
                        a.rounds,
                        a.squared_error / a.rounds as f64,
                        b.squared_error / b.rounds as f64
                    ));
                }
            }
        });
        group(ui, |ui| {
            heading(ui, "Duos combat coverage");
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
                        "Baseline: {} of {} complete recordings estimated",
                        r.baseline_estimated, r.baseline_complete
                    ));
                }
                let mut blockers = r.blockers.iter().collect::<Vec<_>>();
                blockers.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                for (name, n) in blockers {
                    rich(ui, format!("{name}: {n} rounds"));
                }
                ui.small("One round can have multiple blockers. Coverage measures available estimates, not prediction accuracy.");
                ui.separator();
                heading(ui, "Duos simulation check");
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
                    ui.colored_label(
                        HONEY,
                        "A small sample, so treat these results as preliminary.",
                    );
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
                    format!("Solo: {} of {} can be estimated", r.solo_estimated, r.solo),
                );
            }
        });
        group(ui, |ui| {
            heading(ui, "Changes from the last version");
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
            ui.small(format!("{} added, {} missing", r.added, r.missing));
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
        group(ui, |ui| self.update_section(ui));
        heading(ui, "Local data");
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
            "Restart MechaBob to use refreshed card definitions. Match data stays on this computer.",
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
                    self.cat.turns.date.get(..10).unwrap_or_default()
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
            .checkbox(
                &mut enabled,
                Text::new("Check for updates daily at launch")
                    .font(egui::FontId::proportional(15.)),
            )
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
        let (file, script) = mechabob::setup::LAUNCHER;
        let startup = mechabob::setup::startup_folder()
            .unwrap_or_default()
            .join(file);
        let mut boot = fs::read_to_string(&startup).is_ok_and(|t| t == script);
        if ui
            .checkbox(
                &mut boot,
                Text::new("Start with Windows and wait for Hearthstone")
                    .font(egui::FontId::proportional(15.)),
            )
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
                    let items = mechabob::model::list(&v[key])
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>();
                    rich(
                        ui,
                        format!(
                            "{label}: {}",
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
            styled(ui, info, 15., MUTED);
        }
        ui.separator();
        heading(ui, "Your refresh habits");
        ui.small("How often you bought something right after a paid refresh, before upgrading, freezing or refreshing again.");
        for (mode, groups) in ["Duos", "Solo"]
            .into_iter()
            .zip(self.profile.habits.samples)
        {
            for (label, (buys, n)) in ["other refreshes", "after dropping below the buy price"]
                .into_iter()
                .zip(groups)
            {
                if n > 0 {
                    rich(
                        ui,
                        format!("{mode}, {label}: bought next {buys} of {n} times"),
                    );
                }
            }
        }
        ui.separator();
        heading(ui, "Your win model");
        ui.label("Learned on this computer from the last board of every turn you played. Each game is tested with earlier games only. A lower error is better.");
        for (mode, m) in ["Duos", "Solo"]
            .into_iter()
            .zip(&self.profile.models)
            .filter(|(mode, _)| !hide_solo || *mode == "Duos")
        {
            group(ui, |ui| {
                tag(ui, mode);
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
                            "Prediction error {:.3}. Always guessing your average win rate scores {:.3}.",
                            m.error, m.baseline
                        ),
                    );
                }
                ui.small(if m.tested < 60 {
                    "Still collecting. It needs 60 tested rounds."
                } else if m.error >= m.baseline {
                    "Not in use, because it did not beat your average."
                } else {
                    "In use. It settles close calls, by 0.45 points at most."
                });
            });
        }
    }
}
/// `BOBAI_TEST_INPUT` as a list such as `Ctrl+K|=shield|Enter|@600,300`.
/// `=` types text, `@` clicks, `~` drags from one point to another and `^`
/// does the same without letting go.
fn script() -> Vec<Option<egui::Event>> {
    let Ok(raw) = env::var("BOBAI_TEST_INPUT") else {
        return vec![];
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let points = |s: &str| {
        let n = s
            .split(',')
            .filter_map(|n| n.parse::<f32>().ok())
            .collect::<Vec<_>>();
        n.as_chunks::<2>()
            .0
            .iter()
            .map(|p| egui::pos2(p[0], p[1]))
            .collect::<Vec<_>>()
    };
    let mut all = vec![None; 4];
    for item in raw.split('|') {
        if let Some(text) = item.strip_prefix('=') {
            all.push(Some(egui::Event::Text(text.into())));
        } else if let Some(line) = item.strip_prefix(['@', '~', '^']) {
            let line = points(line);
            let (Some(&a), Some(&b)) = (line.first(), line.last()) else {
                continue;
            };
            all.extend([
                Some(egui::Event::PointerMoved(a)),
                Some(button(a, true)),
                Some(egui::Event::PointerMoved(a.lerp(b, 0.5))),
                Some(egui::Event::PointerMoved(b)),
            ]);
            if !item.starts_with('^') {
                all.push(Some(button(b, false)));
            }
        } else {
            let (command, name) = match item.strip_prefix("Ctrl+") {
                Some(name) => (true, name),
                None => (false, item),
            };
            if let Some(key) = egui::Key::from_name(name) {
                for pressed in [true, false] {
                    all.push(Some(egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: egui::Modifiers {
                            ctrl: command,
                            command,
                            ..Default::default()
                        },
                    }));
                }
            }
        }
        all.extend(vec![None; 3]);
    }
    all.reverse();
    all
}
impl eframe::App for Desk {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if self.shot.is_some() {
            // Whatever the real mouse does stays out of the picture.
            let mouse = |e: &egui::Event| {
                matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::MouseMoved(_)
                        | egui::Event::PointerButton { .. }
                )
            };
            input.events.retain(|e| !mouse(e));
        }
        if self.shot.is_some()
            && !self.table.busy()
            && let Some(event) = self.script.pop()
        {
            input.events.extend(event);
        }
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
        if self.updating.poll() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.page == CHECKS {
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
        if matches!(self.page, HOME | REPLAY | FLAGS | CHECKS | NOTES | DRILLS) {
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
        if let Some((_, rx)) = &self.task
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
        self.enter(ctx);
        let narrow = ctx.screen_rect().width() < 960.;
        self.sync_settings(ctx);
        self.settle_flags();
        self.shortcuts(ctx);
        let scenic = self.scenic();
        if scenic {
            backdrop(ctx, self.scroll, self.page == LIVE, menu_width(narrow));
        } else {
            let page = if self.page == CHECKS { DATA } else { self.page };
            let busy = if narrow { 100. } else { 140. };
            let more = if narrow { 330. } else { 480. };
            let busy = busy + if page == REPLAY { more } else { 0. };
            shelf(ctx, page, menu_width(narrow), narrow, busy);
        }
        self.menu(ctx, narrow);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color::TRANSPARENT)
                    .inner_margin(if narrow { 14 } else { 22 }),
            )
            .show(ctx, |ui| {
                self.header(ui, narrow);
                if !scenic {
                    ui.add_space(if narrow { 6. } else { 24. });
                }
                match self.page {
                    // These two scroll their own panes.
                    CARDS => return self.browse(ui),
                    BUILDS => return self.strategy(ui),
                    DATA | CHECKS => self.data_tabs(ui),
                    _ => {}
                }
                let mut area = egui::ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false]);
                if self.shot.is_some()
                    && let Some(y) = env::var("BOBAI_TEST_SCROLL")
                        .ok()
                        .and_then(|v| v.parse().ok())
                {
                    area = area.vertical_scroll_offset(y);
                }
                let shown = area.show(ui, |ui| {
                    // Leave the scroll bar its own lane.
                    ui.set_max_width(ui.available_width() - 12.);
                    match self.page {
                        HOME => self.overview(ui),
                        LIVE => self.live(ui),
                        REPLAY => self.replay(ui),
                        OVERLAY => self.layout(ui),
                        DATA => self.data_panel(ui),
                        CHECKS => self.validation(ui),
                        SIMULATOR => self.simulator_page(ui),
                        FLAGS => self.flags_page(ui),
                        NOTES => self.notes_page(ui),
                        DRILLS => self.drill_page(ui),
                        TABLE => self.practice_page(ui),
                        _ => self.duos_link(ui),
                    }
                });
                self.scroll = if scenic { shown.state.offset.y } else { 0. };
            });
        self.windows(ctx);
        self.note_window(ctx);
        self.toasts(ctx);
        card_preview(ctx, &self.cat, &mut self.art);
        if let Some(folder) = &self.shot {
            if self.script.is_empty()
                && !self.progress.busy()
                && !self.simulator.busy()
                && !self.table.busy()
                && !(self.thinker.as_ref()).is_some_and(|t| t.busy())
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
