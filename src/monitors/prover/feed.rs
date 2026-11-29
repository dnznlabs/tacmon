//! Drives the ports: one task per source, each sending what it read as an event. A read that fails is sent as
//! `None`, so the state can keep the last value and show its source as not answering.

use super::{
    config::Refresh,
    model::{Ceremony, Health, HelpDesk, LogEntry, Mining, PoolState, Room, Timing, Unit},
    ports::{Ports, QUEUE},
};
use crate::{monitors::common::feed::Out, shell::monitor::Wake};
use std::time::Duration;
use tokio::{
    sync::mpsc::{Receiver, channel},
    time::sleep,
};

#[derive(Debug)]
pub enum Event {
    Log(LogEntry),
    Health(Option<Health>),
    Mining(Option<Mining>),
    HelpDesk(Option<HelpDesk>),
    Ceremony(Option<Ceremony>),
    /// The inner `None`: the read answered, and there is no finished proof to have times for.
    Timing(Option<Option<Timing>>),
    /// The inner `None`: the ceremony's tool has not run.
    CeremonySaid(Option<Option<String>>),
    Unit(Option<Unit>),
    Room(Option<Room>),
    Pool(Option<PoolState>),
}

/// `unit` is whether the unit is asked about at all: with no command for it, nothing is run. Must be called inside the runtime.
pub fn start(ports: Ports, refresh: &Refresh, unit: bool, wake: Wake) -> Receiver<Event> {
    let (tx, rx) = channel(QUEUE);
    let out = Out { tx, wake };
    let Ports { prover, notes, machine, pool, log } = ports;

    let o = out.clone();
    tokio::spawn(async move {
        let mut entries = log.start();
        while let Some(entry) = entries.recv().await {
            if !o.send(Event::Log(entry)).await {
                return;
            }
        }
    });

    let (o, every) = (out.clone(), Duration::from_secs(refresh.api_secs.max(1)));
    tokio::spawn(async move {
        loop {
            let (health, mining, helpdesk, ceremony) = tokio::join!(prover.health(), prover.mining(), prover.helpdesk(), prover.ceremony());
            let read = [Event::Health(health.ok()), Event::Mining(mining.ok()), Event::HelpDesk(helpdesk.ok()), Event::Ceremony(ceremony.ok())];
            for ev in read {
                if !o.send(ev).await {
                    return;
                }
            }
            sleep(every).await;
        }
    });

    if let Some(pool) = pool {
        // not under 30 s: a shared public service, whose count moves by the minute
        let (o, every) = (out.clone(), Duration::from_secs(refresh.pool_secs.max(30)));
        tokio::spawn(async move {
            loop {
                if !o.send(Event::Pool(pool.state().await.ok())).await {
                    return;
                }
                sleep(every).await;
            }
        });
    }

    let (o, every) = (out, Duration::from_secs(refresh.files_secs.max(1)));
    tokio::spawn(async move {
        loop {
            let (timing, said, room) = tokio::join!(notes.timing(), notes.ceremony_said(), machine.room());
            if !o.send(Event::Timing(timing.ok())).await || !o.send(Event::CeremonySaid(said.ok())).await || !o.send(Event::Room(room.ok())).await {
                return;
            }
            if unit && !o.send(Event::Unit(machine.unit().await.ok())).await {
                return;
            }
            sleep(every).await;
        }
    });

    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitors::prover::{
        adapters::memory::{Memory, create_memory_ports},
        model::Level,
    };
    use std::sync::{Arc, atomic::AtomicBool};
    use tokio::sync::mpsc::unbounded_channel;

    #[tokio::test]
    async fn every_port_is_read_and_sent_on() {
        let data = Memory { timing: Some(Timing([1, 2, 3, 4])), ..Default::default() };
        let (wake_tx, _wake_rx) = unbounded_channel();
        let wake = Wake::new(wake_tx, Arc::new(AtomicBool::new(false)));

        let mut rx = start(create_memory_ports(data, vec![LogEntry::plain(Level::Info, "a line")]), &Refresh::default(), true, wake);

        const FAILED: usize = 10;
        let mut seen = [false; FAILED];
        while seen.iter().any(|s| !s) {
            let ev = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.expect("an event in time").expect("the feed");
            let at = match ev {
                Event::Log(_) => 0,
                Event::Health(h) => h.map_or(FAILED, |_| 1),
                Event::Mining(m) => m.map_or(FAILED, |_| 2),
                Event::HelpDesk(h) => h.map_or(FAILED, |_| 3),
                Event::Ceremony(c) => c.map_or(FAILED, |_| 4),
                Event::Timing(t) => t.flatten().map_or(FAILED, |_| 5),
                Event::CeremonySaid(s) => s.map_or(FAILED, |_| 6),
                Event::Unit(u) => u.map_or(FAILED, |_| 7),
                Event::Room(r) => r.map_or(FAILED, |_| 8),
                Event::Pool(p) => p.map_or(FAILED, |_| 9),
            };
            assert!(at < FAILED, "a read failed");
            seen[at] = true;
        }
    }
}
