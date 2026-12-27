//! Finds the other devices in the network and keeps the notes alike, on threads of its own.

use std::collections::HashMap;
use std::fs::{self, File, TryLockError as FileLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use knowlify_core::vault::Vault;

use crate::beacon::{address, networks, Beacon, PORT};
use crate::channel::{name_of, Channel, Keys};
use crate::known::Known;
use crate::pair::{new_code, pair};
use crate::session::{follow, greet, lead, Report};
use crate::store::Store;
use crate::timing::Timing;
use crate::SyncError;

/// First byte of a connection: what it is for.
const FOR_SYNC: u8 = b'S';
const FOR_PAIRING: u8 = b'P';

const BEACON_EVERY: Duration = Duration::from_secs(3);
/// Changes by other programs are noticed after this time at the latest.
const LOOK_EVERY: Duration = Duration::from_secs(60);
const CONNECT_TIME: Duration = Duration::from_secs(5);
/// The other device may first have to look through all its notes.
const ANSWER_TIME: Duration = Duration::from_secs(60);

/// Until then a caller must have shown who it is, or a pairing must be done.
const STRANGER_TIME: Duration = Duration::from_secs(10);
/// Devices with a code that are remembered at most.
const MAX_SHOWING: usize = 16;

/// A code is shown for this long, and gone after so many wrong tries.
const CODE_TIME: Duration = Duration::from_secs(5 * 60);
const MAX_TRIES: u32 = 5;
/// How long to look for a device that shows a code.
const SEARCH_TIME: Duration = Duration::from_secs(12);

/// Connections from others at the same time.
const MAX_CALLS: usize = 8;

/// Problems shown at most.
const MAX_PROBLEMS: usize = 20;

/// How it stands with another device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    /// Not in the network, or Knowlify is closed there.
    Away,
    /// Found.
    Present,
    /// Notes are being exchanged.
    Busy,
}

/// A known device, for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Its short name for [`Engine::forget`].
    pub id: String,
    /// What it calls itself.
    pub name: String,
    /// Whether it is there.
    pub contact: Contact,
    /// When both were alike the last time, in milliseconds since 1970.
    pub last: Option<i64>,
}

/// How far getting to know another device is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Pairing {
    /// Nothing is going on.
    #[default]
    Idle,
    /// This code must be typed on the other device.
    Showing(String),
    /// Looking for the device that shows the typed code.
    Searching,
    /// The device with this name is known now.
    Done(String),
    /// It did not work; the reason.
    Failed(String),
}

/// Everything the user may want to know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The known devices.
    pub devices: Vec<DeviceStatus>,
    /// How far getting to know another one is.
    pub pairing: Pairing,
    /// Grows when notes on this device were changed for another one: then the list must be read again.
    pub changes: u64,
    /// What did not work the last time.
    pub problems: Vec<String>,
    /// Where this device can be reached, for typing on the other one if it is not found.
    pub addresses: Vec<String>,
}

enum Job {
    /// Look for changed notes.
    Look,
    /// Make the notes alike with this device.
    Sync(String, SocketAddrV4),
    /// Get to know the device that shows this code, there or anywhere.
    Pair(String, Option<SocketAddrV4>),
    Stop,
}

struct Code {
    code: String,
    until: Instant,
    tries: u32,
}

#[derive(Default)]
struct State {
    timing: HashMap<String, Timing>,
    /// Devices a round is planned or running with.
    busy: Vec<String>,
    code: Option<Code>,
    /// Devices that show a code, and when they were heard.
    showing: HashMap<String, (SocketAddrV4, Instant)>,
    pairing: Pairing,
    changes: u64,
    problems: Vec<String>,
    digest: Option<String>,
}

struct Shared {
    name: String,
    keys: Keys,
    id: String,
    port: u16,
    store: Mutex<Store>,
    known: Mutex<Known>,
    state: Mutex<State>,
    jobs: mpsc::Sender<Job>,
    is_stopped: AtomicBool,
    /// The next beacon must not wait.
    hurry: AtomicBool,
    calls: AtomicUsize,
    /// A look at the notes is planned already.
    will_look: AtomicBool,
    /// What the user was told last.
    shown: Mutex<Option<Status>>,
    on_change: Box<dyn Fn(Status) + Send + Sync>,
    /// Locked as long as this is alive.
    _alone: File,
}

/// A thread that crashed must not take the others along; everything locked stays valid at every step.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> i64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |t| i64::try_from(t.as_millis()).unwrap_or(i64::MAX))
}

/// Keeps the notes alike as long as it exists.
pub struct Engine {
    shared: Arc<Shared>,
}

impl Engine {
    /// Begins. Keys, known devices and what is known about the notes are kept in `folder`, outside the vault.
    /// `name` is what other devices show for this one. `on_change` gets each new status, on other threads; it
    /// must be quick and must not use the engine. Only one engine can use `folder` at a time.
    pub fn start(
        vault: Vault,
        folder: &Path,
        name: String,
        on_change: impl Fn(Status) + Send + Sync + 'static,
    ) -> Result<Self, SyncError> {
        fs::create_dir_all(folder)?;
        let alone = File::create(folder.join("in-use"))?;
        match alone.try_lock() {
            Ok(()) => {}
            Err(FileLockError::WouldBlock) => return Err(SyncError::InUse),
            // Where files cannot be locked, there is only one window anyway (Android).
            Err(FileLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => {}
            Err(FileLockError::Error(e)) => return Err(e.into()),
        }
        let known = Known::open(folder)?;
        let keys = known.keys().clone();
        let id = name_of(keys.public());
        let any = |port| (Ipv4Addr::UNSPECIFIED, port);
        // Another Knowlify on this computer may have the usual port.
        let listener = TcpListener::bind(any(PORT)).or_else(|_| TcpListener::bind(any(0)))?;
        let beacons = UdpSocket::bind(any(PORT)).or_else(|_| UdpSocket::bind(any(0)))?;
        beacons.set_broadcast(true)?;
        beacons.set_read_timeout(Some(Duration::from_millis(500)))?;
        let (jobs, todo) = mpsc::channel();
        let shared = Arc::new(Shared {
            name,
            port: listener.local_addr()?.port(),
            store: Mutex::new(Store::open(vault, id.clone(), folder)),
            keys,
            id,
            known: Mutex::new(known),
            state: Mutex::default(),
            jobs,
            is_stopped: AtomicBool::new(false),
            hurry: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
            will_look: AtomicBool::new(false),
            shown: Mutex::default(),
            on_change: Box::new(on_change),
            _alone: alone,
        });
        let listen = shared.clone();
        thread::spawn(move || listen.answer_calls(&listener));
        let find = shared.clone();
        thread::spawn(move || find.exchange_beacons(&beacons));
        let work = shared.clone();
        thread::spawn(move || work.work(&todo));
        Ok(Engine { shared })
    }

    /// A note was changed on this device: the others get it soon.
    pub fn note_changed(&self) {
        if !self.shared.will_look.swap(true, Ordering::Relaxed) {
            let _ = self.shared.jobs.send(Job::Look);
        }
    }

    /// Shows a new code (see [`Pairing::Showing`]) for five minutes.
    pub fn show_code(&self) -> Result<(), SyncError> {
        let code = new_code()?;
        let mut state = lock(&self.shared.state);
        state.pairing = Pairing::Showing(code.clone());
        state.code = Some(Code {
            code,
            until: Instant::now() + CODE_TIME,
            tries: 0,
        });
        drop(state);
        self.shared.tell();
        Ok(())
    }

    /// The user typed the code that another device shows, and maybe where that is.
    pub fn enter_code(&self, code: &str, at: Option<&str>) {
        let code = code.chars().filter(char::is_ascii_digit).collect();
        let at = at.map(str::trim).filter(|at| !at.is_empty());
        let place = at.and_then(address);
        let mut state = lock(&self.shared.state);
        state.code = None;
        if at.is_some() && place.is_none() {
            let text = "This is no address. It looks like 192.168.178.20.";
            state.pairing = Pairing::Failed(text.to_owned());
        } else {
            state.pairing = Pairing::Searching;
            let _ = self.shared.jobs.send(Job::Pair(code, place));
        }
        drop(state);
        self.shared.tell();
    }

    /// The user is done with getting to know a device.
    pub fn end_pairing(&self) {
        let mut state = lock(&self.shared.state);
        state.code = None;
        state.pairing = Pairing::Idle;
        drop(state);
        self.shared.tell();
    }

    /// Forgets a device: nothing is exchanged with it any more. Its notes stay as they are.
    pub fn forget(&self, id: &str) -> Result<(), SyncError> {
        lock(&self.shared.known).forget(id)?;
        self.shared.tell();
        Ok(())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // The lock: from now on `on_change` is not called any more.
        let shown = lock(&self.shared.shown);
        self.shared.is_stopped.store(true, Ordering::Relaxed);
        drop(shown);
        let _ = self.shared.jobs.send(Job::Stop);
        // Ends waiting for a call.
        let me = SocketAddr::from((Ipv4Addr::LOCALHOST, self.shared.port));
        let _ = TcpStream::connect_timeout(&me, Duration::from_millis(200));
    }
}

/// A connection. Until the other side is trusted, there is an end to everything together, so that nobody can
/// keep it open by sending very slowly.
struct Line {
    stream: TcpStream,
    until: Option<Instant>,
}

impl Line {
    fn new(stream: TcpStream) -> io::Result<Self> {
        // Some systems hand the listener's settings on.
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        Ok(Line {
            stream,
            until: Some(Instant::now() + STRANGER_TIME),
        })
    }

    fn call(place: SocketAddrV4, reason: u8) -> io::Result<Self> {
        let mut line = Line::new(TcpStream::connect_timeout(&place.into(), CONNECT_TIME)?)?;
        line.write_all(&[reason])?;
        Ok(line)
    }

    /// The other side is known: it gets the time it needs.
    fn trust(&mut self) {
        self.until = None;
    }

    fn time(&self) -> io::Result<Option<Duration>> {
        let Some(until) = self.until else {
            return Ok(Some(ANSWER_TIME));
        };
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        Ok(Some(left))
    }
}

impl Read for Line {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(self.time()?)?;
        self.stream.read(buffer)
    }
}

impl Write for Line {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(self.time()?)?;
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl Shared {
    fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::Relaxed)
    }

    /// Tells the network and the user that something is new.
    fn tell(&self) {
        self.hurry.store(true, Ordering::Relaxed);
        self.show();
    }

    /// Tells the user what is new, if anything. Nothing else may be locked.
    fn show(&self) {
        let mut shown = lock(&self.shown);
        let status = self.status();
        if !self.is_stopped() && shown.as_ref() != Some(&status) {
            *shown = Some(status.clone());
            (self.on_change)(status);
        }
    }

    fn status(&self) -> Status {
        let devices = lock(&self.known).devices().to_vec();
        let state = lock(&self.state);
        let time = Instant::now();
        let devices = devices.into_iter().map(|device| {
            let id = device.id();
            let is_present = state.timing.get(&id).is_some_and(|t| t.is_present(time));
            let contact = if state.busy.contains(&id) {
                Contact::Busy
            } else if is_present {
                Contact::Present
            } else {
                Contact::Away
            };
            DeviceStatus {
                id,
                name: device.name,
                contact,
                last: device.last,
            }
        });
        let addresses = networks().into_iter().map(|(ip, _)| match self.port {
            PORT => ip.to_string(),
            port => format!("{ip}:{port}"),
        });
        Status {
            devices: devices.collect(),
            pairing: state.pairing.clone(),
            changes: state.changes,
            problems: state.problems.clone(),
            addresses: addresses.collect(),
        }
    }

    // ---- Finding each other

    fn exchange_beacons(&self, socket: &UdpSocket) {
        let mut next = Instant::now();
        let mut buffer = [0; 256];
        while !self.is_stopped() {
            if self.hurry.swap(false, Ordering::Relaxed) || Instant::now() >= next {
                next = Instant::now() + BEACON_EVERY;
                self.send_beacons(socket);
                // A device may have left, or a code may be too old.
                self.show();
            }
            match socket.recv_from(&mut buffer) {
                Ok((len, SocketAddr::V4(from))) => {
                    if let Some(beacon) = Beacon::from_bytes(&buffer[..len]) {
                        self.heard(socket, from, &beacon);
                    }
                }
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                // For example no network at the moment, or a device that is gone (Windows).
                Err(_) => thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    fn beacon(&self, is_reply: bool) -> Option<Beacon> {
        let mut state = lock(&self.state);
        if state
            .code
            .as_ref()
            .is_some_and(|c| Instant::now() >= c.until)
        {
            state.code = None;
            state.pairing = Pairing::Idle;
        }
        Some(Beacon {
            device: self.id.clone(),
            digest: state.digest.clone()?,
            port: self.port,
            is_reply,
            is_pairing: state.code.is_some(),
        })
    }

    fn send_beacons(&self, socket: &UdpSocket) {
        // Not before the notes were looked through for the first time.
        let Some(beacon) = self.beacon(false) else {
            return;
        };
        let everybody = networks().into_iter().map(|(_, all)| all);
        let mut places: Vec<_> = everybody.map(|ip| SocketAddrV4::new(ip, PORT)).collect();
        // Some networks hold back what is meant for everybody.
        let known = lock(&self.known);
        let last = known.devices().iter().filter_map(|d| d.address);
        places.extend(last.map(|place| SocketAddrV4::new(*place.ip(), PORT)));
        drop(known);
        for place in places {
            let _ = socket.send_to(&beacon.to_bytes(), place);
        }
    }

    fn heard(&self, socket: &UdpSocket, from: SocketAddrV4, beacon: &Beacon) {
        if beacon.device == self.id {
            return;
        }
        let place = SocketAddrV4::new(*from.ip(), beacon.port);
        let id = &beacon.device;
        let is_known = lock(&self.known).devices().iter().any(|d| d.id() == *id);
        if (is_known || beacon.is_pairing) && !beacon.is_reply {
            if let Some(mine) = self.beacon(true) {
                let _ = socket.send_to(&mine.to_bytes(), from);
            }
        }
        let time = Instant::now();
        let mut state = lock(&self.state);
        let showing = &mut state.showing;
        showing.retain(|other, (_, heard)| other != id && heard.elapsed() < SEARCH_TIME);
        // Anybody can claim to show a code, so there is a limit.
        if beacon.is_pairing && showing.len() < MAX_SHOWING {
            showing.insert(id.clone(), (place, time));
        }
        let Some(mine) = state.digest.clone().filter(|_| is_known) else {
            return;
        };
        let timing = state.timing.entry(id.clone()).or_default();
        let was_present = timing.is_present(time);
        let digests = [&*mine, &*beacon.digest];
        let is_due = timing.heard(digests, self.id < *id, time) && !state.busy.contains(id);
        if is_due {
            state.busy.push(id.clone());
            let _ = self.jobs.send(Job::Sync(id.clone(), place));
        }
        drop(state);
        if is_due || !was_present {
            self.show();
        }
    }

    // ---- Working through the jobs

    fn work(&self, todo: &mpsc::Receiver<Job>) {
        self.look();
        let mut next = Instant::now() + LOOK_EVERY;
        while !self.is_stopped() {
            let wait = next.saturating_duration_since(Instant::now());
            match todo.recv_timeout(wait) {
                Ok(Job::Look) | Err(RecvTimeoutError::Timeout) => {
                    self.look();
                    next = Instant::now() + LOOK_EVERY;
                }
                Ok(Job::Sync(id, place)) => self.sync_with(&id, place),
                Ok(Job::Pair(code, place)) => self.pair_with(&code, place),
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Looks for changed notes and tells the others.
    fn look(&self) {
        // Before looking: what changes from now on needs another look.
        self.will_look.store(false, Ordering::Relaxed);
        let result = self.look_in(&mut lock(&self.store));
        if let Err(e) = result {
            self.show_problems(vec![e.to_string()]);
        }
    }

    fn look_in(&self, store: &mut Store) -> Result<(), SyncError> {
        let is_new = store.look(now())?;
        if is_new {
            store.keep()?;
        }
        let digest = store.digest();
        let mut state = lock(&self.state);
        if state.digest.as_ref() != Some(&digest) {
            state.digest = Some(digest);
            self.hurry.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn show_problems(&self, mut problems: Vec<String>) {
        problems.truncate(MAX_PROBLEMS);
        let mut state = lock(&self.state);
        if state.problems != problems {
            state.problems = problems;
            drop(state);
            self.show();
        }
    }

    fn sync_with(&self, id: &str, place: SocketAddrV4) {
        let start = Instant::now();
        let mut store = lock(&self.store);
        let result = self.lead(id, place, &mut store);
        self.finish(id, Some(place), result, store, start);
    }

    fn lead(&self, id: &str, place: SocketAddrV4, store: &mut Store) -> Result<Report, SyncError> {
        self.look_in(store)?;
        let mut channel = Channel::open(Line::call(place, FOR_SYNC)?, &self.keys, None, true)?;
        if name_of(&channel.peer) != id || !lock(&self.known).knows(&channel.peer) {
            return Err(SyncError::Untrusted);
        }
        channel.stream().trust();
        let name = greet(&mut channel, &self.name, false)?;
        lock(&self.known).update(id, |d| d.name = name)?;
        lead(&mut channel, store, now())
    }

    /// After a round, whoever led it: remembers and shows what came of it.
    fn finish(
        &self,
        id: &str,
        place: Option<SocketAddrV4>,
        result: Result<Report, SyncError>,
        store: MutexGuard<'_, Store>,
        start: Instant,
    ) {
        // Also after an unfinished round: what was changed until then is known.
        let kept = store.keep();
        let digest = store.digest();
        drop(store);
        let mut state = lock(&self.state);
        state.busy.retain(|busy| busy != id);
        state.digest = Some(digest);
        let timing = state.timing.entry(id.to_owned()).or_default();
        let has_problems = result.as_ref().is_ok_and(|r| !r.problems.is_empty());
        timing.finished(has_problems, start, Instant::now());
        if result.as_ref().is_ok_and(|r| !r.changed.is_empty()) || result.is_err() {
            state.changes += 1;
        }
        drop(state);
        match result {
            Ok(report) => {
                let is_fine = report.problems.is_empty();
                let updated = lock(&self.known).update(id, |device| {
                    if is_fine {
                        device.last = Some(now());
                    }
                    device.address = place.or(device.address);
                });
                let mut problems = report.problems;
                problems.extend(kept.and(updated).err().map(|e| e.to_string()));
                self.show_problems(problems);
            }
            // The device was closed or left the network, or both called at once: the next beacon tells.
            Err(SyncError::Io(_) | SyncError::Busy) => {}
            Err(e) => self.show_problems(vec![e.to_string()]),
        }
        self.tell();
    }

    fn pair_with(&self, code: &str, place: Option<SocketAddrV4>) {
        let end = Instant::now() + SEARCH_TIME;
        let mut result = Err(
            "No device with a code was found. Are both in the same Wi-Fi, and \
            does the other one show a code right now?"
                .to_owned(),
        );
        loop {
            let places: Vec<SocketAddrV4> = match place {
                Some(place) => vec![place],
                None => {
                    let state = lock(&self.state);
                    let showing = state.showing.values();
                    let fresh = showing.filter(|(_, heard)| heard.elapsed() < SEARCH_TIME);
                    fresh.map(|(place, _)| *place).collect()
                }
            };
            let is_wanted =
                || !self.is_stopped() && lock(&self.state).pairing == Pairing::Searching;
            for place in &places {
                if !is_wanted() {
                    break;
                }
                match self.meet(*place, code) {
                    Ok(name) => {
                        result = Ok(name);
                        break;
                    }
                    Err(e) => result = Err(e.to_string()),
                }
            }
            if !places.is_empty() || Instant::now() >= end || !is_wanted() {
                break;
            }
            self.hurry.store(true, Ordering::Relaxed);
            thread::sleep(Duration::from_millis(500));
        }
        let mut state = lock(&self.state);
        // The user may have closed the page or asked for a code in the meantime.
        if state.pairing == Pairing::Searching {
            state.pairing = match result {
                Ok(name) => Pairing::Done(name),
                Err(reason) => Pairing::Failed(reason),
            };
        }
        drop(state);
        self.tell();
    }

    fn meet(&self, place: SocketAddrV4, code: &str) -> Result<String, SyncError> {
        let stream = Line::call(place, FOR_PAIRING)?;
        let met = pair(stream, &self.keys, code, true).and_then(|mut channel| {
            let name = greet(&mut channel, &self.name, false)?;
            Ok((channel, name))
        });
        let (channel, name) = met.map_err(|e| match e {
            // With a wrong code the other side just hangs up.
            SyncError::Io(_) => SyncError::Untrusted,
            e => e,
        })?;
        self.remember(channel.peer, &name, Some(place))?;
        Ok(name)
    }

    fn remember(
        &self,
        public: Vec<u8>,
        name: &str,
        place: Option<SocketAddrV4>,
    ) -> Result<(), SyncError> {
        let id = name_of(&public);
        let mut known = lock(&self.known);
        known.add(public, name.to_owned())?;
        known.update(&id, |d| d.address = place.or(d.address))?;
        drop(known);
        lock(&self.state).timing.remove(&id);
        Ok(())
    }

    // ---- Being called

    fn answer_calls(self: &Arc<Self>, listener: &TcpListener) {
        loop {
            let call = listener.accept();
            if self.is_stopped() {
                return;
            }
            let Ok((stream, _)) = call else {
                thread::sleep(Duration::from_millis(200));
                continue;
            };
            if self.calls.fetch_add(1, Ordering::Relaxed) >= MAX_CALLS {
                self.calls.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let shared = self.clone();
            thread::spawn(move || {
                // Whoever calls and sends nonsense is none of the user's business.
                let _ = shared.answer(stream);
                shared.calls.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }

    fn answer(&self, stream: TcpStream) -> Result<(), SyncError> {
        let mut line = Line::new(stream)?;
        let mut reason = [0];
        line.read_exact(&mut reason)?;
        match reason[0] {
            FOR_SYNC => self.answer_sync(Channel::open(line, &self.keys, None, false)?),
            FOR_PAIRING => self.answer_pairing(line),
            _ => Err(SyncError::Protocol),
        }
    }

    fn answer_sync(&self, mut channel: Channel<Line>) -> Result<(), SyncError> {
        if !lock(&self.known).knows(&channel.peer) {
            return Err(SyncError::Untrusted);
        }
        channel.stream().trust();
        let start = Instant::now();
        let id = name_of(&channel.peer);
        let mut store = match self.store.try_lock() {
            Ok(store) => store,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return greet(&mut channel, &self.name, true).map(drop);
            }
        };
        lock(&self.state).busy.push(id.clone());
        self.show();
        let result = self.look_in(&mut store).and_then(|()| {
            let name = greet(&mut channel, &self.name, false)?;
            lock(&self.known).update(&id, |d| d.name = name)?;
            follow(&mut channel, &mut store, now())
        });
        self.finish(&id, None, result, store, start);
        Ok(())
    }

    fn answer_pairing(&self, stream: Line) -> Result<(), SyncError> {
        let mut state = lock(&self.state);
        let code = state.code.as_mut().ok_or(SyncError::Untrusted)?;
        code.tries += 1;
        if code.tries > MAX_TRIES || Instant::now() >= code.until {
            state.code = None;
            let text = "The code was typed wrong too often or is too old. Please show a new one.";
            state.pairing = Pairing::Failed(text.to_owned());
            drop(state);
            self.tell();
            return Err(SyncError::Untrusted);
        }
        let code = code.code.clone();
        drop(state);
        let mut channel = pair(stream, &self.keys, &code, false)?;
        let name = greet(&mut channel, &self.name, false)?;
        self.remember(channel.peer, &name, None)?;
        let mut state = lock(&self.state);
        state.code = None;
        state.pairing = Pairing::Done(name);
        drop(state);
        self.tell();
        Ok(())
    }
}
