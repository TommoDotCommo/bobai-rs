//! Optional live link between two Duos partners. Off by default. Partners connect
//! directly with a shared code. There is no MechaBob server, and every message after
//! the greeting is encrypted and authenticated with keys derived from that code.
use crate::{board_code, log::Seen, model::*, planner::Action};
use anyhow::{Context, Result, bail, ensure};
use ring::{
    aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey},
    hkdf::{HKDF_SHA256, Salt},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub const PORT: u16 = 47655;
const MAGIC: &[u8; 8] = b"BOBLINK1";
const STATUS: &str = "link-status.txt";
const MAX_FRAME: usize = 128 * 1024;
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Stop using partner data soon after updates stop arriving.
const FRESH: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Off,
    Host,
    Join,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mode: Mode,
    pub address: String,
    pub code: String,
}
impl Config {
    const FILE: &'static str = "link.json";
    pub fn load(root: &Path) -> Self {
        fs::read(root.join(Self::FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let temp = root.join(format!("{}.tmp", Self::FILE));
        fs::write(&temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, root.join(Self::FILE))?;
        Ok(())
    }
}
/// 80 random bits, grouped so it can be read aloud.
pub fn new_code() -> Result<String> {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("No secure random source"))?;
    Ok(bytes
        .chunks(4)
        .map(|c| {
            c.iter()
                .map(|b| LETTERS[usize::from(b & 31)] as char)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("-"))
}
fn secret(code: &str) -> Result<Vec<u8>> {
    let clean = code
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
        .map(|b| match b.to_ascii_uppercase() {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            b => b,
        })
        .collect::<Vec<_>>();
    ensure!(
        clean.len() == 16 && clean.iter().all(|b| LETTERS.contains(b)),
        "The pairing code has 16 letters and numbers"
    );
    Ok(clean)
}
/// This computer's address on the local network. Sends nothing.
pub fn local_address() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// What a partner sees. No account names, match IDs or log text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Share {
    pub turn: i32,
    pub phase: String,
    pub hero: String,
    pub gold: i32,
    pub tier: i32,
    pub level: Option<i32>,
    pub gems: Gems,
    pub deity: Option<Deity>,
    pub build: Option<String>,
    pub plan: String,
    board: Vec<Value>,
    hand: Vec<Value>,
}
impl Share {
    pub fn new(s: &State, plan: Option<&Action>, build: Option<&str>) -> Option<Self> {
        (s.mode == "duos" && s.turn > 0).then(|| Self {
            turn: s.turn,
            phase: s.phase.clone(),
            hero: s.hero_card_id.clone().unwrap_or_default(),
            gold: s.gold,
            tier: s.tavern_tier,
            level: s.tavern_upgrade_cost,
            gems: s.gems,
            deity: s.deity,
            build: build.map(str::to_owned),
            plan: plan.map_or_else(String::new, |a| a.text.clone()),
            board: s.board.iter().map(board_code::slim).collect(),
            // A partner refuses more cards than a hand can usually hold.
            hand: s.hand.iter().take(10).map(board_code::slim).collect(),
        })
    }
    /// Rebuild cards locally and refuse anything out of range.
    fn accept(self, cat: &Catalog) -> Result<Live> {
        ensure!(
            self.board.len() <= 7 && self.hand.len() <= 10,
            "Too many cards"
        );
        ensure!(
            (1..=200).contains(&self.turn) && self.hero.len() <= 80,
            "Bad header"
        );
        let cards = |list: Vec<Value>| {
            list.into_iter()
                .enumerate()
                .map(|(i, v)| board_code::restore(v, i, cat))
                .collect::<Result<Vec<_>>>()
        };
        Ok(Live {
            version: 0,
            turn: self.turn,
            hero: self.hero,
            gold: self.gold.clamp(0, 999),
            tier: self.tier.clamp(0, 7),
            build: self
                .build
                .and_then(|n| cat.builds.iter().position(|b| b.name == n)),
            // Shown on screen, so keep it to one short printable line.
            plan: self
                .plan
                .chars()
                .filter(|c| !c.is_control())
                .take(90)
                .collect(),
            gems: (self.gems.0.clamp(1, 100_000), self.gems.1.clamp(1, 100_000)),
            deity: self.deity,
            board: cards(self.board)?,
            hand: cards(self.hand)?,
        })
    }
}
/// A checked snapshot from the partner's MechaBob.
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// Grows with each changed snapshot from this connection.
    pub version: u64,
    pub turn: i32,
    pub hero: String,
    pub gold: i32,
    pub tier: i32,
    pub build: Option<usize>,
    pub plan: String,
    pub gems: Gems,
    pub deity: Option<Deity>,
    pub board: Vec<Card>,
    pub hand: Vec<Card>,
}
impl Live {
    /// Only trust a snapshot for the teammate and turn on this screen.
    pub fn matches(&self, s: &State, teammate: &str) -> bool {
        s.mode == "duos" && self.turn == s.turn && !teammate.is_empty() && self.hero == teammate
    }
    /// Planner code expects sightings from an earlier turn, so a live board uses
    /// the freshest age it accepts.
    pub fn seen(&self, s: &State, hero: &str) -> Seen {
        Seen {
            turn: s.turn - 1,
            hero: hero.into(),
            tier: self.tier,
            board: self.board.clone(),
            gems: self.gems,
            deity: self.deity,
            ..Default::default()
        }
    }
    pub fn copies(&self, name: &str) -> usize {
        self.board
            .iter()
            .chain(&self.hand)
            .filter(|c| c.minion() && !c.golden && c.name == name)
            .count()
    }
    /// Cards that would finish a triple for the partner.
    pub fn wanted(&self) -> Vec<String> {
        let mut names = self
            .board
            .iter()
            .chain(&self.hand)
            .filter(|c| c.minion() && !c.golden && self.copies(&c.name) == 2)
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();
        names.sort();
        names.dedup();
        names
    }
}

struct Channel {
    stream: TcpStream,
    send: (LessSafeKey, u64),
    recv: (LessSafeKey, u64),
    buffer: Vec<u8>,
}
fn nonce(n: u64) -> Nonce {
    let mut b = [0u8; 12];
    b[4..].copy_from_slice(&n.to_be_bytes());
    Nonce::assume_unique_for_key(b)
}
impl Channel {
    fn open(mut stream: TcpStream, code: &str, host: bool) -> Result<Self> {
        let code = secret(code)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut mine = [0u8; 32];
        SystemRandom::new()
            .fill(&mut mine)
            .map_err(|_| anyhow::anyhow!("No secure random source"))?;
        stream.write_all(MAGIC)?;
        stream.write_all(&mine)?;
        let (mut magic, mut theirs) = ([0u8; 8], [0u8; 32]);
        stream.read_exact(&mut magic)?;
        ensure!(magic == *MAGIC, "The other side is not a matching MechaBob");
        stream.read_exact(&mut theirs)?;
        ensure!(mine != theirs, "Connected to itself");
        let (a, b) = if host { (mine, theirs) } else { (theirs, mine) };
        let prk = Salt::new(HKDF_SHA256, &[a, b].concat()).extract(&code);
        let key = |label: &[u8]| -> Result<LessSafeKey> {
            let info = [label];
            let okm = prk
                .expand(&info, &CHACHA20_POLY1305)
                .map_err(|_| anyhow::anyhow!("Key setup failed"))?;
            Ok(LessSafeKey::new(UnboundKey::from(okm)))
        };
        let (host_key, join_key) = (key(b"bobai host")?, key(b"bobai join")?);
        let (send, recv) = if host {
            (host_key, join_key)
        } else {
            (join_key, host_key)
        };
        let mut out = Self {
            stream,
            send: (send, 0),
            recv: (recv, 0),
            buffer: vec![],
        };
        // Prove both sides hold the code before sharing or trusting anything.
        out.write(b"ready")?;
        let start = Instant::now();
        out.stream
            .set_read_timeout(Some(Duration::from_millis(200)))?;
        loop {
            if let Some(m) = out.read()? {
                ensure!(m == b"ready", "Unexpected greeting");
                return Ok(out);
            }
            ensure!(start.elapsed() < Duration::from_secs(5), "No answer");
        }
    }
    fn write(&mut self, message: &[u8]) -> Result<()> {
        let mut data = message.to_vec();
        self.send
            .0
            .seal_in_place_append_tag(nonce(self.send.1), Aad::empty(), &mut data)
            .map_err(|_| anyhow::anyhow!("Encryption failed"))?;
        self.send.1 += 1;
        ensure!(data.len() <= MAX_FRAME, "Message too large");
        self.stream.write_all(&(data.len() as u32).to_be_bytes())?;
        self.stream.write_all(&data)?;
        Ok(())
    }
    /// Returns None when no complete message has arrived yet.
    fn read(&mut self) -> Result<Option<Vec<u8>>> {
        loop {
            if let Some(head) = self.buffer.first_chunk::<4>() {
                let n = u32::from_be_bytes(*head) as usize;
                ensure!((16..=MAX_FRAME).contains(&n), "Bad message size");
                if self.buffer.len() >= 4 + n {
                    let mut data = self.buffer[4..4 + n].to_vec();
                    self.buffer.drain(..4 + n);
                    let plain = self
                        .recv
                        .0
                        .open_in_place(nonce(self.recv.1), Aad::empty(), &mut data)
                        .map_err(|_| anyhow::anyhow!("The pairing codes do not match"))?;
                    self.recv.1 += 1;
                    return Ok(Some(plain.to_vec()));
                }
            }
            let mut chunk = [0u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) => bail!("Partner disconnected"),
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(None);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

#[derive(Default)]
struct Shared {
    outgoing: Mutex<Option<Share>>,
    incoming: Mutex<Option<(Instant, Live)>>,
    status: Mutex<String>,
    stop: AtomicBool,
}
/// Dropping the link closes the connection and stops listening.
pub struct Link {
    shared: Arc<Shared>,
    pub port: u16,
}
impl Drop for Link {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}
impl Link {
    pub fn start(cfg: &Config, cat: Arc<Catalog>) -> Result<Self> {
        Self::start_on(cfg, cat, PORT)
    }
    fn start_on(cfg: &Config, cat: Arc<Catalog>, port: u16) -> Result<Self> {
        secret(&cfg.code)?;
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let cfg = cfg.clone();
        let port = match cfg.mode {
            Mode::Off => bail!("Duos Link is off"),
            Mode::Host => {
                let listener = TcpListener::bind(("0.0.0.0", port))
                    .with_context(|| format!("Cannot listen on port {port}"))?;
                listener.set_nonblocking(true)?;
                let port = listener.local_addr()?.port();
                thread::spawn(move || host(&listener, &cfg.code, &state, &cat));
                port
            }
            Mode::Join => {
                ensure!(
                    !cfg.address.trim().is_empty(),
                    "Enter your partner's address"
                );
                thread::spawn(move || join(&cfg, &state, &cat));
                port
            }
        };
        Ok(Self { shared, port })
    }
    pub fn send(&self, share: Option<Share>) {
        *self.shared.outgoing.lock().unwrap() = share;
    }
    pub fn partner(&self) -> Option<Live> {
        self.shared
            .incoming
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(at, _)| at.elapsed() < FRESH)
            .map(|(_, live)| live.clone())
    }
    pub fn status(&self) -> String {
        self.shared.status.lock().unwrap().clone()
    }
}
/// Follows link.json, so changes made in the Control Centre apply right away.
pub struct Runner {
    root: PathBuf,
    config: Config,
    link: Option<Link>,
    checked: Option<Instant>,
    written: Option<(Instant, String)>,
    error: String,
}
impl Runner {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            config: Config::default(),
            link: None,
            checked: None,
            written: None,
            error: String::new(),
        }
    }
    /// Apply setting changes and return the partner's latest snapshot.
    pub fn poll(&mut self, cat: &Arc<Catalog>) -> Option<Live> {
        if self
            .checked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.checked = Some(Instant::now());
            let next = Config::load(&self.root);
            // A failed start is retried, since the port may free up later.
            if next != self.config || next.mode != Mode::Off && self.link.is_none() {
                self.link = None;
                self.error.clear();
                if next.mode != Mode::Off {
                    match Link::start(&next, cat.clone()) {
                        Ok(link) => self.link = Some(link),
                        Err(e) => self.error = e.to_string(),
                    }
                }
                self.config = next;
            }
            self.report();
        }
        self.link.as_ref()?.partner()
    }
    pub fn active(&self) -> bool {
        self.link.is_some()
    }
    pub fn send(&self, share: Option<Share>) {
        if let Some(link) = &self.link {
            link.send(share);
        }
    }
    fn report(&mut self) {
        if self.config.mode == Mode::Off {
            if self.written.take().is_some() {
                let _ = fs::remove_file(self.root.join(STATUS));
            }
            return;
        }
        let text = self
            .link
            .as_ref()
            .map_or_else(|| self.error.clone(), Link::status);
        if self
            .written
            .as_ref()
            .is_none_or(|(at, old)| *old != text || at.elapsed() > Duration::from_secs(6))
        {
            let _ = fs::write(self.root.join(STATUS), &text);
            self.written = Some((Instant::now(), text));
        }
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        if self.written.is_some() {
            let _ = fs::remove_file(self.root.join(STATUS));
        }
    }
}
/// Connection status from the running tracker, or None when nothing reports.
pub fn status(root: &Path) -> Option<String> {
    let path = root.join(STATUS);
    let age = fs::metadata(&path).ok()?.modified().ok()?.elapsed();
    // A small clock step can put the timestamp in the future.
    if age.is_ok_and(|a| a > Duration::from_secs(20)) {
        return None;
    }
    fs::read_to_string(path).ok()
}
fn say(state: &Shared, text: impl Into<String>) {
    *state.status.lock().unwrap() = text.into();
}
fn pause(state: &Shared, time: Duration) {
    let start = Instant::now();
    while start.elapsed() < time && !state.stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(100));
    }
}
fn host(listener: &TcpListener, code: &str, state: &Shared, cat: &Catalog) {
    say(state, "Waiting for your partner");
    while !state.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let result = stream
                    .set_nonblocking(false)
                    .map_err(Into::into)
                    .and_then(|()| Channel::open(stream, code, true))
                    .and_then(|c| talk(c, state, cat));
                *state.incoming.lock().unwrap() = None;
                if let Err(e) = result {
                    say(state, format!("Waiting for your partner · {e}"));
                }
                // Slow down repeated wrong codes.
                pause(state, Duration::from_millis(500));
            }
            Err(_) => pause(state, Duration::from_millis(200)),
        }
    }
}
fn resolve(address: &str) -> Result<SocketAddr> {
    let address = address.trim();
    let full = if address.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{address}]:{PORT}")
    } else if address.contains(':') {
        address.to_owned()
    } else {
        format!("{address}:{PORT}")
    };
    full.to_socket_addrs()?.next().context("Unknown address")
}
fn join(cfg: &Config, state: &Shared, cat: &Catalog) {
    while !state.stop.load(Ordering::Relaxed) {
        say(state, "Connecting to your partner");
        let result = resolve(&cfg.address)
            .and_then(|a| Ok(TcpStream::connect_timeout(&a, Duration::from_secs(5))?))
            .and_then(|s| Channel::open(s, &cfg.code, false))
            .and_then(|c| talk(c, state, cat));
        *state.incoming.lock().unwrap() = None;
        if let Err(e) = result {
            say(state, format!("Retrying · {e}"));
        }
        pause(state, Duration::from_secs(5));
    }
}
fn talk(mut channel: Channel, state: &Shared, cat: &Catalog) -> Result<()> {
    say(state, "Connected");
    let mut last: Option<Option<Share>> = None;
    let mut sent = Instant::now();
    let mut heard = Instant::now();
    let mut received: Option<Share> = None;
    let mut version = 0;
    while !state.stop.load(Ordering::Relaxed) {
        let next = state.outgoing.lock().unwrap().clone();
        if last.as_ref() != Some(&next) || sent.elapsed() > Duration::from_secs(5) {
            channel.write(&serde_json::to_vec(&next)?)?;
            last = Some(next);
            sent = Instant::now();
        }
        if let Some(bytes) = channel.read()? {
            heard = Instant::now();
            let share: Option<Share> = serde_json::from_slice(&bytes)?;
            let mut incoming = state.incoming.lock().unwrap();
            if share.is_some() && share == received {
                if let Some((at, _)) = incoming.as_mut() {
                    *at = Instant::now();
                }
                continue;
            }
            received.clone_from(&share);
            version += 1;
            // A card missing from an older catalog should not drop the link.
            *incoming = share
                .and_then(|s| s.accept(cat).ok())
                .map(|live| (Instant::now(), Live { version, ..live }));
        }
        ensure!(heard.elapsed() < FRESH, "Partner stopped responding");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalog() -> Arc<Catalog> {
        let mut cat = Catalog::default();
        cat.cards.insert(
            "A".into(),
            Def {
                card_id: "A".into(),
                name: "Twin".into(),
                card_type: "MINION".into(),
                ..Default::default()
            },
        );
        Arc::new(cat)
    }
    fn state(turn: i32) -> State {
        let c = Card {
            card_id: "A".into(),
            name: "Twin".into(),
            attack: 4,
            health: 5,
            ..Default::default()
        };
        State {
            mode: "duos".into(),
            phase: "recruit".into(),
            turn,
            gold: 7,
            tavern_tier: 4,
            hero_card_id: Some("HERO".into()),
            board: vec![c.clone()],
            hand: vec![c],
            ..Default::default()
        }
    }
    fn until<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Some(v) = f() {
                return Some(v);
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
    fn pair(join_code: &str) -> (Link, Link) {
        let code = "ABCD-EFGH-JKMN-PQRS";
        let host = Link::start_on(
            &Config {
                mode: Mode::Host,
                code: code.into(),
                ..Default::default()
            },
            catalog(),
            0,
        )
        .unwrap();
        let join = Link::start_on(
            &Config {
                mode: Mode::Join,
                code: join_code.into(),
                address: format!("127.0.0.1:{}", host.port),
            },
            catalog(),
            0,
        )
        .unwrap();
        (host, join)
    }
    #[test]
    fn partners_exchange_live_boards() {
        // Lowercase, no dashes and O for 0 style typing still match.
        let (host, join) = pair("abcdefghjkmnpqrs");
        host.send(Share::new(&state(6), None, None));
        join.send(Share::new(&state(7), None, None));
        let got = until(|| join.partner()).expect("host board");
        assert_eq!((got.turn, got.gold, got.tier), (6, 7, 4));
        assert_eq!(got.wanted(), ["Twin"]);
        assert!(got.matches(&state(6), "HERO"));
        assert!(!got.matches(&state(7), "HERO"));
        assert!(!got.matches(&state(6), "OTHER"));
        assert_eq!(until(|| host.partner()).expect("join board").turn, 7);
        host.send(Share::new(&state(8), None, None));
        assert!(until(|| join.partner().filter(|p| p.turn == 8)).is_some());
        drop(host);
        assert!(until(|| join.partner().is_none().then_some(())).is_some());
    }
    #[test]
    fn wrong_code_shares_nothing() {
        let (host, join) = pair("ZZZZ-ZZZZ-ZZZZ-ZZZZ");
        host.send(Share::new(&state(6), None, None));
        join.send(Share::new(&state(6), None, None));
        assert!(until(|| join.status().contains("Retrying").then_some(())).is_some());
        assert!(join.partner().is_none() && host.partner().is_none());
    }
    #[test]
    fn codes_are_random_and_checked() {
        let a = new_code().unwrap();
        assert_eq!(a.len(), 19);
        assert_ne!(a, new_code().unwrap());
        assert!(secret(&a).is_ok());
        assert!(secret("short").is_err());
    }
    #[test]
    fn oversized_shares_are_refused() {
        let cat = catalog();
        let mut s = state(6);
        s.board = vec![s.board[0].clone(); 8];
        assert!(Share::new(&s, None, None).unwrap().accept(&cat).is_err());
        // Cards can arrive in a full hand. The partner still gets the first ten.
        let mut s = state(6);
        s.hand = vec![s.hand[0].clone(); 12];
        let share = Share::new(&s, None, None).unwrap();
        assert_eq!(share.accept(&cat).unwrap().hand.len(), 10);
        let mut share = Share::new(&state(6), None, None).unwrap();
        share.plan = format!("Buy\n{}", "x".repeat(500));
        assert_eq!(share.accept(&cat).unwrap().plan.len(), 90);
        assert!(
            Share::new(
                &State {
                    mode: "solo".into(),
                    ..state(6)
                },
                None,
                None
            )
            .is_none()
        );
    }
}
