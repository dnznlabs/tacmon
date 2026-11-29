//! What the prover monitor needs from the outside, one trait per capability. The feed and the state depend on these
//! and never on an adapter: a new transport is a new file in `adapters/` and nothing else.

use super::model::{Ceremony, Health, HelpDesk, LogEntry, Mining, PoolState, Room, Timing, Unit};
pub use crate::monitors::common::ports::{Fut, QUEUE};
use std::sync::Arc;
use tokio::sync::mpsc::Receiver;

/// The prover itself: whether it is well, and what each of its jobs is doing. Every method is a read.
pub trait Prover: Send + Sync {
    fn health(&self) -> Fut<'_, Health>;
    fn mining(&self) -> Fut<'_, Mining>;
    fn helpdesk(&self) -> Fut<'_, HelpDesk>;
    fn ceremony(&self) -> Fut<'_, Ceremony>;
}

/// What the prover keeps on disk that its API does not give.
pub trait Notes: Send + Sync {
    /// How long the last finished proof's stages took. `None`: no proof has finished here yet.
    fn timing(&self) -> Fut<'_, Option<Timing>>;
    /// The last thing the ceremony's tool said. `None`: it has not run.
    fn ceremony_said(&self) -> Fut<'_, Option<String>>;
}

/// What the machine gives the prover: a proof and the ceremony each need room, and say little when they have none.
pub trait Machine: Send + Sync {
    fn unit(&self) -> Fut<'_, Unit>;
    fn room(&self) -> Fut<'_, Room>;
}

/// The proof pool's own API. Optional: it is the one thing this monitor asks outside the machine. Asking sends
/// nothing of the operator's, but whoever answers learns where a prover is watched from.
pub trait Pool: Send + Sync {
    fn state(&self) -> Fut<'_, PoolState>;
}

/// The prover's log, oldest first, then live. The stream ends when the adapter can give no more.
pub trait LogFeed: Send {
    /// Called once, inside the runtime.
    fn start(self: Box<Self>) -> Receiver<LogEntry>;
}

pub struct Ports {
    pub prover: Arc<dyn Prover>,
    pub notes: Arc<dyn Notes>,
    pub machine: Arc<dyn Machine>,
    /// `None`: the pool is not asked, and nothing leaves the machine.
    pub pool: Option<Arc<dyn Pool>>,
    pub log: Box<dyn LogFeed>,
}
