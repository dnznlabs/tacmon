//! The prover as the pages see it: no I/O, no wire formats. Times are whole seconds.

pub use crate::monitors::common::model::Level;

/// The four stages of one proof, in the order the prover goes through them.
pub const STAGES: [&str; 4] = ["core", "shrink", "wrap", "groth16"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Health {
    /// A proof is being made now: the owner's own or the pool's. `/health` does not say which.
    pub busy: bool,
    /// The owner's own proofs waiting behind it.
    pub queued: u64,
    /// The program's verification key, as the prover derived it at start.
    pub vkey: String,
    /// The device that hashes leaves. `None`: the CPU.
    pub gpu: Option<String>,
}

/// A piece of work under way: a pool proof, or a help desk question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    /// How long it has run.
    pub secs: u64,
    /// Which of `STAGES` a proof is in, where the prover says.
    pub stage: Option<String>,
    /// What is left of it, by how long the stages took on this machine last time.
    pub eta: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Salt {
    /// Grinding is set up to run. Whether it runs now is `paused_for`.
    pub on: bool,
    /// Salts tried a second.
    pub rate: f64,
    /// The fewest leading zero bits a salt must have to count as a share.
    pub min_bits: u64,
    pub scheme: String,
    pub threads: u64,
    /// At the lowest priority, so everything else on the machine comes first.
    pub background: bool,
    /// Why no salt is ground now ("proving", "battery", "not mining"). `None`: it grinds.
    pub paused_for: Option<String>,
    /// What the pool has counted for this miner today, as it named each figure. Empty: it has not said today.
    pub today: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mining {
    pub on: bool,
    /// The address the points go to. Empty: none is set.
    pub miner: String,
    /// The pool proof being made now.
    pub job: Option<Job>,
    /// Pool proofs made and taken since the prover started.
    pub proved: u64,
    /// `None`: the answer did not say.
    pub salt: Option<Salt>,
}

/// How far the help desk's model has come onto this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fetch {
    pub fetching: bool,
    pub fetched: u64,
    pub total: u64,
    /// Why the last fetch ended without the model. Empty: it did not, or none has run.
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpDesk {
    pub on: bool,
    /// The desk the questions come from.
    pub api: String,
    pub installed: bool,
    pub model_running: bool,
    /// Questions answered since the prover started.
    pub served: u64,
    pub job: Option<Job>,
    /// How long the machine must sit idle before it answers.
    pub idle_secs_needed: u64,
    /// `None`: the prover is set never to fetch the model itself.
    pub fetch: Option<Fetch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ceremony {
    pub on: bool,
    /// The prover's own word: "idle", "contributing", "done", or a sentence.
    pub state: String,
    /// Why it is not contributing. Empty: it gave no reason.
    pub error: String,
    /// `Some` once this machine has contributed: its place in the ceremony, where the receipt says.
    pub receipt: Option<Option<u64>>,
}

/// How long each of `STAGES` took the last time a proof finished on this machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Timing(pub [u64; 4]);

impl Timing {
    pub fn total(&self) -> u64 {
        self.0.iter().fold(0, |sum, s| sum.saturating_add(*s))
    }
}

/// The proof pool as a whole, by its own count: every prover's work, not this one's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoolState {
    /// Proofs waiting for a prover, and proofs some prover has now.
    pub queued: u64,
    pub leased: u64,
    /// How long the oldest has waited.
    pub oldest_queued_secs: u64,
    pub done_today: u64,
    pub miners_today: u64,
}

/// The prover as the service manager sees it. A figure it does not keep is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unit {
    /// "active", "failed", "activating": the manager's own word.
    pub state: String,
    /// Bytes of memory it holds now, and the most it has held since it started.
    pub memory: Option<u64>,
    pub peak: Option<u64>,
    /// Processor time it has used since it started.
    pub cpu_secs: Option<u64>,
    /// Times the manager has started it again by itself.
    pub restarts: Option<u64>,
}

/// The machine's memory, in bytes: all of it, and what a program could still be given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Room {
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// A proof a page on this machine asked for.
    Own,
    Pool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Made, and for a pool proof taken by the pool.
    Proved,
    /// Not made, or made and not taken.
    Failed,
}

/// What a log line says beyond being a line in the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// The prover started and took this long to be ready. Every count "this run" starts again here.
    Ready(u64),
    /// A pool proof was started.
    Leased(String),
    /// A proof ended. `note` is what came of it: the points, or why it failed.
    Ended { whose: Whose, id: String, outcome: Outcome, secs: Option<u64>, note: String },
    /// The pool gave no work, and why.
    NoLease(String),
    /// The pool counted this many salt shares.
    Shares(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// "HH:MM:SS", UTC, where the line carries a time.
    pub time: String,
    /// Seconds since 1970 when it was written, where the line says.
    pub at: Option<u64>,
    pub level: Level,
    pub msg: String,
    pub signal: Option<Signal>,
}

impl LogEntry {
    /// A line that is not the prover's own (a reader's trouble).
    pub fn plain(level: Level, msg: impl Into<String>) -> Self {
        Self { time: "--:--:--".into(), at: None, level, msg: msg.into(), signal: None }
    }
}
