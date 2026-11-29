//! Every port answered from memory: the backend for tests and for `--demo`. It reads nothing and sends nothing.

use crate::monitors::prover::{
    model::{Ceremony, Fetch, Health, HelpDesk, Job, Level, LogEntry, Mining, Outcome, PoolState, Room, Salt, Signal, Timing, Unit, Whose},
    ports::{Fut, LogFeed, Machine, Notes, Pool, Ports, Prover, QUEUE},
};
use std::sync::Arc;
use tokio::sync::mpsc::{Receiver, channel};

#[derive(Debug, Clone, Default)]
pub struct Memory {
    pub health: Health,
    pub mining: Mining,
    pub helpdesk: HelpDesk,
    pub ceremony: Ceremony,
    pub timing: Option<Timing>,
    pub ceremony_said: Option<String>,
    pub unit: Unit,
    pub room: Room,
    pub pool: PoolState,
}

impl Pool for Memory {
    fn state(&self) -> Fut<'_, PoolState> {
        Box::pin(async move { Ok(self.pool) })
    }
}

impl Machine for Memory {
    fn unit(&self) -> Fut<'_, Unit> {
        Box::pin(async move { Ok(self.unit.clone()) })
    }
    fn room(&self) -> Fut<'_, Room> {
        Box::pin(async move { Ok(self.room) })
    }
}

impl Prover for Memory {
    fn health(&self) -> Fut<'_, Health> {
        Box::pin(async move { Ok(self.health.clone()) })
    }
    fn mining(&self) -> Fut<'_, Mining> {
        Box::pin(async move { Ok(self.mining.clone()) })
    }
    fn helpdesk(&self) -> Fut<'_, HelpDesk> {
        Box::pin(async move { Ok(self.helpdesk.clone()) })
    }
    fn ceremony(&self) -> Fut<'_, Ceremony> {
        Box::pin(async move { Ok(self.ceremony.clone()) })
    }
}

impl Notes for Memory {
    fn timing(&self) -> Fut<'_, Option<Timing>> {
        Box::pin(async move { Ok(self.timing) })
    }
    fn ceremony_said(&self) -> Fut<'_, Option<String>> {
        Box::pin(async move { Ok(self.ceremony_said.clone()) })
    }
}

/// Gives its entries once, then stays open and silent, as a quiet prover's log does.
pub struct MemoryLog(pub Vec<LogEntry>);

impl LogFeed for MemoryLog {
    fn start(self: Box<Self>) -> Receiver<LogEntry> {
        let (tx, rx) = channel(QUEUE);
        tokio::spawn(async move {
            for e in self.0 {
                if tx.send(e).await.is_err() {
                    return;
                }
            }
            tx.closed().await;
        });
        rx
    }
}

pub fn create_memory_ports(data: Memory, log: Vec<LogEntry>) -> Ports {
    let m = Arc::new(data);
    Ports { prover: m.clone(), notes: m.clone(), machine: m.clone(), pool: Some(m), log: Box::new(MemoryLog(log)) }
}

/// A prover two minutes into the third stage of a pool proof, with a morning's work behind it. All of it made up.
pub fn create_demo_ports(now: u64) -> Ports {
    const MINER: &str = "0x00000000000000000000000000000000000d3a10";
    let data = Memory {
        health: Health { busy: true, queued: 0, vkey: format!("0x00{}", "5a".repeat(31)), gpu: None },
        mining: Mining {
            on: true,
            miner: MINER.into(),
            job: Some(Job { id: "7c41d09e".into(), secs: 246, stage: Some("wrap".into()), eta: Some(71) }),
            proved: 3,
            salt: Some(Salt {
                on: true,
                rate: 5_640_000.0,
                min_bits: 32,
                scheme: "market".into(),
                threads: 2,
                background: true,
                paused_for: Some("proving".into()),
                today: vec![("shares".into(), "14".into()), ("best".into(), "37".into())],
            }),
        },
        helpdesk: HelpDesk {
            on: true,
            api: "https://helpdesk.example".into(),
            installed: false,
            model_running: false,
            served: 0,
            job: None,
            idle_secs_needed: 300,
            fetch: Some(Fetch { fetching: true, fetched: 1_180_000_000, total: 2_740_937_888, error: String::new() }),
        },
        ceremony: Ceremony { on: true, state: "idle".into(), error: "the ceremony tool exited with exit status: 1; see ceremony/log".into(), receipt: None },
        timing: Some(Timing([92, 34, 131, 58])),
        ceremony_said: Some("could not join the queue: the prover pool is not taking turns right now; people are waiting".into()),
        unit: Unit { state: "active".into(), memory: Some(6_900 << 20), peak: Some(7_400 << 20), cpu_secs: Some(9_240), restarts: Some(0) },
        room: Room { total: 32 << 30, available: 21 << 30 },
        pool: PoolState { queued: 6, leased: 4, oldest_queued_secs: 48, done_today: 1_109, miners_today: 407 },
    };
    let line = |ago: u64, level: Level, msg: &str, signal: Option<Signal>| {
        let at = now.saturating_sub(ago);
        LogEntry { time: format!("{:02}:{:02}:{:02}", at % 86_400 / 3600, at % 3600 / 60, at % 60), at: Some(at), level, msg: msg.into(), signal }
    };
    let ended = |whose, id: &str, outcome, secs, note: &str| Some(Signal::Ended { whose, id: id.into(), outcome, secs, note: note.into() });
    let log = vec![
        line(11_400, Level::Info, "ready in 21 s, vkey 0x005a…5a5a, leaf hashing on the CPU", Some(Signal::Ready(21))),
        line(11_399, Level::Info, "grinding salts on 2 of 8 cores between proofs, at the lowest priority, only on the charger", None),
        line(11_399, Level::Info, "listening on 127.0.0.1:47815", None),
        line(11_340, Level::Warn, "ceremony contribution not made: the ceremony tool exited with exit status: 1; see ceremony/log", None),
        line(10_900, Level::Info, &format!("proving pool job 19ab03f2 for {MINER}"), Some(Signal::Leased("19ab03f2".into()))),
        line(
            10_580,
            Level::Info,
            &format!("pool job 19ab03f2 proved in 318 s, 10 points to {MINER}"),
            ended(Whose::Pool, "19ab03f2", Outcome::Proved, Some(318), "10 points"),
        ),
        line(9_100, Level::Info, &format!("9 salt shares counted for {MINER}"), Some(Signal::Shares(9))),
        line(7_300, Level::Info, "job 4be2c6a09d1f7e35 done in 309 s", ended(Whose::Own, "4be2c6a09d1f7e35", Outcome::Proved, Some(309), "")),
        line(6_200, Level::Info, &format!("proving pool job a3310c7d for {MINER}"), Some(Signal::Leased("a3310c7d".into()))),
        line(
            5_885,
            Level::Info,
            &format!("pool job a3310c7d proved in 314 s, 10 points to {MINER}"),
            ended(Whose::Pool, "a3310c7d", Outcome::Proved, Some(314), "10 points"),
        ),
        line(4_000, Level::Info, &format!("proving pool job e08f5b21 for {MINER}"), Some(Signal::Leased("e08f5b21".into()))),
        line(
            3_690,
            Level::Warn,
            "pool job e08f5b21 not taken: the lease ran out",
            ended(Whose::Pool, "e08f5b21", Outcome::Failed, None, "not taken: the lease ran out"),
        ),
        line(2_400, Level::Info, &format!("5 salt shares counted for {MINER}"), Some(Signal::Shares(5))),
        line(1_900, Level::Info, &format!("proving pool job 55d0e1c8 for {MINER}"), Some(Signal::Leased("55d0e1c8".into()))),
        line(
            1_590,
            Level::Info,
            &format!("pool job 55d0e1c8 proved in 311 s, 10 points to {MINER}"),
            ended(Whose::Pool, "55d0e1c8", Outcome::Proved, Some(311), "10 points"),
        ),
        line(246, Level::Info, &format!("proving pool job 7c41d09e for {MINER}"), Some(Signal::Leased("7c41d09e".into()))),
    ];
    create_memory_ports(data, log)
}
