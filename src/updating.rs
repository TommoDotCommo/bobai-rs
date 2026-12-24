//! The card that offers a new version and the steps behind its button.
use super::*;
use mechabob::{
    setup::{self, RELEASES},
    update::{self, Step},
};
use std::sync::{
    Mutex,
    mpsc::{Receiver, Sender},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(super) enum Note {
    Looking,
    Fetching(Step),
    Swapping,
    /// The version on this computer is the newest.
    Newest,
    Found(String),
    /// What went wrong, and the same with its cause.
    Failed(String, String),
    /// The new version is starting. This window has to go.
    Restart,
}
#[derive(Default)]
pub(super) struct Updating {
    now: Option<Note>,
    job: Option<Receiver<Note>>,
    /// The first start after an update.
    arrived: bool,
}
impl Updating {
    pub(super) fn new(root: &Path) -> Self {
        let now = match env::var("BOBAI_TEST_UPDATE").as_deref() {
            Ok("load") => Some(Note::Fetching(Step::Download(45))),
            Ok("fail") => Some(Note::Failed(
                "The download stopped".into(),
                "The download stopped: connection reset".into(),
            )),
            _ => None,
        };
        // What the last update left behind can go: this version has started.
        if let Ok(home) = update::home() {
            thread::spawn(move || update::clean(&home));
        }
        Self {
            now,
            job: None,
            arrived: update::arrived(root)
                || env::var("BOBAI_TEST_UPDATE").is_ok_and(|v| v == "done"),
        }
    }
    /// True when this window should close for the new version.
    pub(super) fn poll(&mut self) -> bool {
        let Some(job) = &self.job else { return false };
        while let Ok(note) = job.try_recv() {
            let last = !matches!(note, Note::Looking | Note::Fetching(_) | Note::Swapping);
            let restart = matches!(note, Note::Restart);
            self.now = Some(note);
            if last {
                self.job = None;
                return restart;
            }
        }
        false
    }
    fn start(&mut self, root: &Path, install: bool) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.now = Some(Note::Looking);
        let root = root.to_owned();
        thread::spawn(move || {
            let last = work(&root, install, &tx)
                .unwrap_or_else(|e| Note::Failed(e.to_string(), format!("{e:#}")));
            let _ = tx.send(last);
        });
    }
}
/// Held while programs are being replaced.
static SWAP: Mutex<()> = Mutex::new(());
/// Closing the window must not cut an update in half.
pub(super) fn finish() {
    drop(SWAP.lock());
}
fn work(root: &Path, install: bool, tx: &Sender<Note>) -> Result<Note> {
    let tag = setup::check_release(root)
        .context("Could not look for a new version")?
        .tag;
    if !setup::newer(&tag, VERSION) {
        return Ok(Note::Newest);
    }
    if !install {
        return Ok(Note::Found(tag));
    }
    let home = update::home()?;
    let staged = update::fetch(&home, &tag, &mut |step| {
        let _ = tx.send(Note::Fetching(step));
    })?;
    let _whole = SWAP.lock();
    let _ = tx.send(Note::Swapping);
    anyhow::ensure!(
        !tray::playing(),
        "Hearthstone was opened in the meantime. Close it and try again"
    );
    let tracking = tray::status() != "Tracker off";
    anyhow::ensure!(
        tray::stop(),
        "The tracker is still saving a game. Try again in a moment"
    );
    if let Err(e) = staged.install() {
        if tracking {
            let _ = launch("wait-game");
        }
        return Err(e);
    }
    update::note(root);
    std::process::Command::new(home.join("mechabob-overlay.exe"))
        .args(["after", &std::process::id().to_string(), "centre"])
        .spawn()
        .context("The update is in place. Close this window and start MechaBob again")?;
    Ok(Note::Restart)
}

fn news(ui: &mut Panel, tag: &str) {
    ui.hyperlink_to("What's new", format!("{RELEASES}/tag/{tag}"));
}
impl Desk {
    /// The offer on the home page. Quiet while there is nothing to say.
    pub(super) fn update_card(&mut self, ui: &mut Panel) {
        if self.updating.arrived {
            box_ui(ui, |ui| {
                bar_wrapped(ui, |ui| {
                    styled(ui, format!("MechaBob is now v{VERSION}"), 17., CREAM);
                    news(ui, &format!("v{VERSION}"));
                    if ui.button("Close").clicked() {
                        self.updating.arrived = false;
                    }
                });
            });
        }
        if let Some(tag) = self.progress.update.clone() {
            box_ui(ui, |ui| self.offer(ui, &tag));
        }
    }
    /// The same offer on the data page, which can also look for a new version.
    pub(super) fn update_section(&mut self, ui: &mut Panel) {
        heading(ui, format!("MechaBob v{VERSION}"));
        if let Some(Note::Found(tag)) = &self.updating.now {
            self.progress.update = Some(tag.clone());
        }
        if let Some(tag) = self.progress.update.clone() {
            return self.offer(ui, &tag);
        }
        ui.horizontal_wrapped(|ui| {
            let busy = self.updating.job.is_some();
            if ui
                .add_enabled(!busy, egui::Button::new("Look for a new version"))
                .clicked()
            {
                self.updating.start(&self.root, false);
            }
            match &self.updating.now {
                Some(Note::Newest) => tag(ui, "This is the newest version"),
                Some(Note::Failed(e, cause)) => {
                    ui.colored_label(ROSE, e).on_hover_text(cause);
                }
                Some(_) => tag(ui, "Looking…"),
                None => {}
            }
        });
    }
    fn offer(&mut self, ui: &mut Panel, tag: &str) {
        let doing = match &self.updating.now {
            Some(Note::Looking) => Some((0., "Looking for the newest version…".to_owned())),
            Some(Note::Fetching(Step::Download(p))) => {
                Some((f32::from(*p) / 100., format!("Downloading · {p}%")))
            }
            Some(Note::Fetching(Step::Check)) => {
                Some((1., "Checking the download and starting it once…".into()))
            }
            Some(Note::Swapping | Note::Restart) => Some((1., "Restarting MechaBob…".into())),
            _ => None,
        };
        if let Some((part, text)) = doing {
            styled(ui, format!("Updating MechaBob to {tag}"), 17., CREAM);
            ui.add(egui::ProgressBar::new(part).fill(HONEY).desired_height(8.));
            ui.small(text);
            return;
        }
        bar_wrapped(ui, |ui| {
            styled(ui, format!("MechaBob {tag} is available"), 17., CREAM);
            news(ui, tag);
            ui.small(format!("You have v{VERSION}"));
        });
        if let Some(Note::Failed(e, cause)) = &self.updating.now {
            ui.colored_label(ROSE, format!("{e}.")).on_hover_text(cause);
        }
        let failed = matches!(self.updating.now, Some(Note::Failed(..)));
        let playing = tray::playing();
        bar_wrapped(ui, |ui| {
            let label = if failed { "Try again" } else { "Update now" };
            if ui.add_enabled(!playing, primary(label)).clicked() {
                self.updating.start(&self.root, true);
            }
            if playing {
                ui.small("Close Hearthstone first, so that no game is lost.");
            } else if failed {
                ui.hyperlink_to("Open the download page", RELEASES);
            } else {
                ui.small(
                    "MechaBob downloads it, closes and opens again. Your games and settings stay.",
                );
            }
        });
    }
}
