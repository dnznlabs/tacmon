//! The prover's JSON and its log lines, read into the model. Neither is a stable interface, so each is read
//! leniently: a figure that is missing is zero or empty, a line that is not recognised is shown as it is, and only
//! an answer missing what it must carry is no answer.

use crate::monitors::{
    common::wire::{kept, text},
    prover::model::{Ceremony, Fetch, Health, HelpDesk, Job, Level, LogEntry, Mining, Outcome, PoolState, Room, STAGES, Salt, Signal, Timing, Unit, Whose},
};
use serde_json::Value;

/// The most figures taken from what the pool counted today, and the most of each that is kept.
const MAX_TODAY: usize = 8;
const MAX_FIGURE: usize = 40;

/// A count or a number of seconds. The prover writes seconds as a rounded float ("12.0"). One that is negative or
/// not a number is none; one too large to hold is the largest there is.
fn whole(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    // `as` stops at the largest value and never wraps
    v.as_f64().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f.round() as u64)
}

fn count(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(whole).unwrap_or(0)
}

fn flag(v: &Value, key: &str) -> Option<bool> {
    v.get(key)?.as_bool()
}

fn word(v: &Value, key: &str) -> String {
    kept(text(v, key))
}

/// `None` unless the prover says it is well: `/health` carries nothing else that could be read as that.
pub fn health(v: &Value) -> Option<Health> {
    if !flag(v, "ok")? {
        return None;
    }
    let gpu = v.get("gpu").and_then(Value::as_str).filter(|g| !g.is_empty()).map(|g| kept(g.to_string()));
    Some(Health { busy: flag(v, "busy")?, queued: count(v, "queued"), vkey: word(v, "vkey"), gpu })
}

fn job(v: &Value) -> Option<Job> {
    v.is_object().then(|| Job {
        id: word(v, "id"),
        secs: count(v, "secs"),
        stage: v.get("stage").and_then(Value::as_str).map(|s| kept(s.to_string())),
        eta: v.get("eta").and_then(whole),
    })
}

fn salt(v: &Value) -> Option<Salt> {
    if !v.is_object() {
        return None;
    }
    // the pool's own count, under the names it gave: shown as they are, since they are not this program's to name
    let today = v.get("today").and_then(Value::as_object).map_or_else(Vec::new, |t| {
        t.iter()
            .filter_map(|(k, v)| {
                let figure = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => return None,
                };
                Some((k.chars().take(MAX_FIGURE).collect(), figure.chars().take(MAX_FIGURE).collect()))
            })
            .take(MAX_TODAY)
            .collect()
    });
    Some(Salt {
        on: flag(v, "on").unwrap_or(false),
        rate: v.get("rate").and_then(Value::as_f64).filter(|r| r.is_finite() && *r >= 0.0).unwrap_or(0.0),
        min_bits: count(v, "minBits"),
        scheme: word(v, "scheme"),
        threads: count(v, "threads"),
        background: flag(v, "background").unwrap_or(false),
        paused_for: v.get("pausedFor").and_then(Value::as_str).map(|s| kept(s.to_string())),
        today,
    })
}

pub fn mining(v: &Value) -> Option<Mining> {
    Some(Mining {
        on: flag(v, "on")?,
        miner: word(v, "miner"),
        job: v.get("job").and_then(job),
        proved: count(v, "proved"),
        salt: v.get("salt").and_then(salt),
    })
}

pub fn helpdesk(v: &Value) -> Option<HelpDesk> {
    // a prover set never to fetch the model leaves all four of these out
    let fetch =
        flag(v, "fetching").map(|fetching| Fetch { fetching, fetched: count(v, "fetched"), total: count(v, "fetch_total"), error: word(v, "fetch_error") });
    Some(HelpDesk {
        on: flag(v, "on")?,
        api: word(v, "api"),
        installed: flag(v, "installed").unwrap_or(false),
        model_running: flag(v, "model_running").unwrap_or(false),
        served: count(v, "served"),
        job: v.get("job").and_then(job),
        idle_secs_needed: count(v, "idle_secs_needed"),
        fetch,
    })
}

pub fn ceremony(v: &Value) -> Option<Ceremony> {
    let state = v.get("state")?.as_str()?;
    let receipt = v.get("receipt").filter(|r| r.is_object()).map(|r| r.get("index").and_then(whole));
    Some(Ceremony { on: flag(v, "on")?, state: kept(state.to_string()), error: word(v, "error"), receipt })
}

/// `None` unless every stage is there: a part of the last proof's times would add up to a shorter proof.
pub fn timing(v: &Value) -> Option<Timing> {
    let mut t = [0; 4];
    for (i, stage) in STAGES.iter().enumerate() {
        t[i] = v.get(stage).and_then(whole)?;
    }
    Some(Timing(t))
}

/// `None` unless it says how much waits: an answer without that is some other page, not an empty pool.
pub fn pool(v: &Value) -> Option<PoolState> {
    Some(PoolState {
        queued: v.get("queued").and_then(whole)?,
        leased: count(v, "leased"),
        oldest_queued_secs: count(v, "oldestQueuedSecs"),
        done_today: count(v, "doneToday"),
        miners_today: count(v, "minersToday"),
    })
}

/// What `systemctl show` prints: a `Key=Value` a line. `None` without a state. A figure the manager does not keep is
/// written "[not set]" or as the largest number there is: either is no figure, not a huge one.
pub fn unit(text: &str) -> Option<Unit> {
    let value = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='));
    let figure = |key: &str| value(key)?.parse::<u64>().ok().filter(|n| *n != u64::MAX);
    Some(Unit {
        state: kept(value("ActiveState").filter(|s| !s.is_empty())?.to_string()),
        memory: figure("MemoryCurrent"),
        peak: figure("MemoryPeak"),
        cpu_secs: figure("CPUUsageNSec").map(|ns| ns / 1_000_000_000),
        restarts: figure("NRestarts"),
    })
}

/// `/proc/meminfo`: its totals are in kB. `None` unless it gives both.
pub fn room(text: &str) -> Option<Room> {
    let kb = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok());
    Some(Room { total: kb("MemTotal:")?.saturating_mul(1024), available: kb("MemAvailable:")?.saturating_mul(1024) })
}

/// The digits a text starts with, as a number.
fn lead(s: &str) -> Option<u64> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    s.get(..digits)?.parse().ok()
}

/// When a line was written and what it says. `journalctl -o short-unix` writes "<seconds>.<micros> <host>
/// <program>[<pid>]: <message>"; a line that does not start that way is all message.
fn stamped(line: &str) -> (Option<u64>, &str) {
    let Some((stamp, rest)) = line.split_once(' ') else { return (None, line) };
    let secs = stamp.split('.').next().unwrap_or("");
    // ten digits: a time between 2001 and 2286, and not a line that happens to start with a number
    if secs.len() != 10 || !stamp.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return (None, line);
    }
    let Ok(at) = secs.parse() else { return (None, line) };
    let said = rest.split_once(' ').and_then(|(_host, r)| r.split_once(": ")).filter(|(program, _)| !program.contains(' '));
    (Some(at), said.map_or(rest, |(_, msg)| msg))
}

fn signal(msg: &str) -> Option<Signal> {
    if let Some(r) = msg.strip_prefix("ready in ") {
        return Some(Signal::Ready(lead(r)?));
    }
    if let Some(r) = msg.strip_prefix("proving pool job ") {
        return Some(Signal::Leased(r.split(' ').next().unwrap_or(r).to_string()));
    }
    if let Some(r) = msg.strip_prefix("pool job ") {
        let (id, what) = r.split_once(' ')?;
        // "proved in 212 s, 10 points to 0x…": the points are the pool's word
        if let Some(p) = what.strip_prefix("proved in ") {
            let note = p.split_once(", ").map_or("", |(_, n)| n.split(" to ").next().unwrap_or(n));
            return Some(Signal::Ended { whose: Whose::Pool, id: id.into(), outcome: Outcome::Proved, secs: lead(p), note: note.into() });
        }
        // "not taken: …", "failed: …; handed back", "has an input this prover cannot read; handed back"
        return Some(Signal::Ended { whose: Whose::Pool, id: id.into(), outcome: Outcome::Failed, secs: None, note: what.into() });
    }
    // "job <id> done in 312 s": a proof a page on this machine asked for
    if let Some(r) = msg.strip_prefix("job ") {
        let mut words = r.split(' ');
        let (id, status, secs) = (words.next()?, words.next()?, words.nth(1).and_then(lead));
        let (outcome, note) = if status == "done" { (Outcome::Proved, "") } else { (Outcome::Failed, status) };
        return Some(Signal::Ended { whose: Whose::Own, id: id.into(), outcome, secs, note: note.into() });
    }
    if let Some(why) = msg.strip_prefix("the pool leases nothing just now: ") {
        return Some(Signal::NoLease(why.into()));
    }
    let (n, _) = msg.split_once(" salt shares counted")?;
    Some(Signal::Shares(n.parse().ok()?))
}

/// One line of the prover's log. The prover writes plain sentences, so how loud a line is comes from what it says.
pub fn log_line(line: &str) -> Option<LogEntry> {
    let line = line.trim_end();
    if line.is_empty() {
        return None;
    }
    let (at, msg) = stamped(line);
    let msg = msg.strip_prefix("tacit-prover: ").unwrap_or(msg);
    let signal = signal(msg);
    let level = match &signal {
        Some(Signal::Ended { outcome: Outcome::Failed, .. } | Signal::NoLease(_)) => Level::Warn,
        Some(_) => Level::Info,
        None if ["could not", "not made", "stopped at start", "failed", "Failed", "FAILED"].iter().any(|w| msg.contains(w)) => Level::Warn,
        None => Level::Info,
    };
    let time = at.map_or_else(|| "--:--:--".to_string(), |at| format!("{:02}:{:02}:{:02}", at % 86_400 / 3600, at % 3600 / 60, at % 60));
    Some(LogEntry { time, at, level, msg: kept(msg.to_string()), signal })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn health_is_only_what_a_well_prover_says_and_an_answer_missing_its_word_is_none() {
        let well = json!({"ok": true, "vkey": "0x00ab", "busy": true, "queued": 2, "gpu": null});
        let (unwell, silent, half) = (json!({"ok": false, "busy": false}), json!({"busy": false, "queued": 0}), json!({"ok": true}));

        let read = (health(&well), health(&unwell), health(&silent), health(&half));

        assert_eq!(read.0, Some(Health { busy: true, queued: 2, vkey: "0x00ab".into(), gpu: None }));
        assert_eq!((read.1, read.2, read.3), (None, None, None));
    }

    #[test]
    fn mining_carries_the_job_and_the_salt_and_seconds_written_as_floats_are_read() {
        let answer = json!({
            "miner": "0xabc", "on": true, "proved": 3,
            "job": {"id": "j1", "secs": 125.0, "stage": "wrap", "eta": 61.0},
            "salt": {"on": true, "rate": 5645700.0, "minBits": 32, "scheme": "market", "threads": 2, "background": true, "pausedFor": "proving",
                     "today": {"shares": 12, "best": 37, "nested": {"x": 1}}},
        });

        let read = mining(&answer).expect("an answer");

        assert_eq!(read.job, Some(Job { id: "j1".into(), secs: 125, stage: Some("wrap".into()), eta: Some(61) }));
        let salt = read.salt.expect("the salt");
        assert_eq!((read.on, read.proved, salt.threads, salt.min_bits, salt.paused_for.as_deref()), (true, 3, 2, 32, Some("proving")));
        // the pool's figures under its own names; what is not a figure is left out
        assert_eq!(salt.today, [("best".to_string(), "37".to_string()), ("shares".to_string(), "12".to_string())]);
    }

    #[test]
    fn an_answer_without_its_switch_is_no_answer_and_a_figure_that_is_not_one_is_never_a_number() {
        let (no_switch, odd) =
            (json!({"miner": "0xabc", "proved": 3}), json!({"on": false, "proved": -4, "job": null, "salt": {"rate": -1.0, "threads": "many"}}));

        let read = (mining(&no_switch), helpdesk(&no_switch), ceremony(&json!({"on": true})), mining(&odd).expect("an answer"));

        assert_eq!((read.0, read.1, read.2), (None, None, None));
        let salt = read.3.salt.clone().expect("the salt");
        assert_eq!((read.3.proved, read.3.job, salt.rate, salt.threads), (0, None, 0.0, 0));
    }

    #[test]
    fn the_help_desk_says_how_far_the_model_has_come_and_the_ceremony_whether_it_has_a_receipt() {
        let desk = json!({"on": true, "api": "https://desk.example", "installed": false, "model_running": false, "served": 0, "job": null,
                          "idle_secs_needed": 300, "fetching": false, "fetched": 1024, "fetch_total": 4096, "fetch_error": "no build for this machine"});
        let never_fetches = json!({"on": false});
        let (idle, done) =
            (json!({"on": true, "state": "idle", "error": "on battery", "receipt": null}), json!({"on": true, "state": "done", "receipt": {"index": 41}}));

        let read = (helpdesk(&desk).expect("an answer"), helpdesk(&never_fetches).expect("an answer"), ceremony(&idle), ceremony(&done));

        assert_eq!(read.0.fetch, Some(Fetch { fetching: false, fetched: 1024, total: 4096, error: "no build for this machine".into() }));
        assert_eq!((read.0.idle_secs_needed, read.1.fetch), (300, None));
        assert_eq!(read.2, Some(Ceremony { on: true, state: "idle".into(), error: "on battery".into(), receipt: None }));
        assert_eq!(read.3.map(|c| c.receipt), Some(Some(Some(41))));
    }

    #[test]
    fn the_last_proofs_times_are_all_four_stages_or_nothing() {
        let (whole, part) = (json!({"core": 90.0, "groth16": 57.0, "shrink": 33.0, "wrap": 133.0}), json!({"core": 90.0, "shrink": 33.0}));

        let read = (timing(&whole), timing(&part));

        assert_eq!((read.0, read.0.map(|t| t.total()), read.1), (Some(Timing([90, 33, 133, 57])), Some(313), None));
    }

    #[test]
    fn the_unit_and_the_machines_memory_are_read_and_a_figure_that_is_not_kept_is_none() {
        let shown = "MemoryCurrent=6669381632\nMemoryPeak=[not set]\nCPUUsageNSec=7546219568000\nNRestarts=18446744073709551615\nActiveState=active\n";
        let meminfo = "MemTotal:       24641340 kB\nMemFree:          100 kB\nMemAvailable:    4317560 kB\n";

        let read = (unit(shown), unit("MemoryCurrent=1\n"), room(meminfo), room("MemTotal: 1 kB\n"));

        assert_eq!(read.0, Some(Unit { state: "active".into(), memory: Some(6_669_381_632), peak: None, cpu_secs: Some(7546), restarts: None }));
        assert_eq!((read.1, read.2, read.3), (None, Some(Room { total: 24_641_340 * 1024, available: 4_317_560 * 1024 }), None));
    }

    #[test]
    fn the_pool_at_large_is_read_and_an_answer_that_does_not_say_what_waits_is_none() {
        let answer =
            json!({"queued": 4, "leased": 2, "doneToday": 1109, "minersToday": 407, "oldestQueuedSecs": 95, "top": [{"miner": "0xabc", "proofs": 11}]});

        let read = (pool(&answer), pool(&json!({"doneToday": 3})), pool(&json!({"error": "not found"})));

        assert_eq!(read.0, Some(PoolState { queued: 4, leased: 2, oldest_queued_secs: 95, done_today: 1109, miners_today: 407 }));
        assert_eq!((read.1, read.2), (None, None));
    }

    #[test]
    fn a_journal_line_gives_its_time_and_what_the_prover_said() {
        let journal = "1795975642.145237 host-1 tacit-prover[199]: tacit-prover: ready in 21 s, vkey 0x00ab, leaf hashing on the CPU";
        let (bare, unit, number) = (
            "tacit-prover: listening on 127.0.0.1:47815",
            "1795975642.1 host-1 systemd[171]: Started tacit-prover.service.",
            "3 salt shares counted for 0xabc",
        );

        let read = [journal, bare, unit, number].map(|l| log_line(l).expect("a line"));

        assert_eq!((read[0].at, read[0].time.as_str(), read[0].signal.clone()), (Some(1_795_975_642), "18:07:22", Some(Signal::Ready(21))));
        assert!(read[0].msg.starts_with("ready in 21 s"));
        assert_eq!((read[1].at, read[1].time.as_str(), read[1].msg.as_str()), (None, "--:--:--", "listening on 127.0.0.1:47815"));
        assert_eq!((read[2].at.is_some(), read[2].msg.as_str()), (true, "Started tacit-prover.service."));
        // a line that starts with a number is not a line with a time
        assert_eq!((read[3].at, read[3].signal.clone()), (None, Some(Signal::Shares(3))));
        assert_eq!(log_line("  "), None);
    }

    #[test]
    fn the_log_says_how_each_proof_ended_and_what_went_wrong_is_a_warning() {
        let ended = |whose, id: &str, outcome, secs, note: &str| Some(Signal::Ended { whose, id: id.into(), outcome, secs, note: note.into() });
        let lines = [
            "tacit-prover: proving pool job p1 for 0xabc",
            "tacit-prover: pool job p1 proved in 212 s, 10 points to 0xabc",
            "tacit-prover: pool job p2 not taken: the lease ran out",
            "tacit-prover: pool job p3 failed: out of memory; handed back",
            "tacit-prover: job 0f1e done in 312 s",
            "tacit-prover: job 0f1e failed in 2 s",
            "tacit-prover: the pool leases nothing just now: come back tomorrow",
            "tacit-prover: help desk: could not get the model: no build",
            "tacit-prover: something this monitor has never seen",
        ];

        let read = lines.map(|l| log_line(l).expect("a line"));

        assert_eq!(
            read.iter().map(|e| e.signal.clone()).collect::<Vec<_>>(),
            [
                Some(Signal::Leased("p1".into())),
                ended(Whose::Pool, "p1", Outcome::Proved, Some(212), "10 points"),
                ended(Whose::Pool, "p2", Outcome::Failed, None, "not taken: the lease ran out"),
                ended(Whose::Pool, "p3", Outcome::Failed, None, "failed: out of memory; handed back"),
                ended(Whose::Own, "0f1e", Outcome::Proved, Some(312), ""),
                ended(Whose::Own, "0f1e", Outcome::Failed, Some(2), "failed"),
                Some(Signal::NoLease("come back tomorrow".into())),
                None,
                None,
            ]
        );
        let warn = |e: &LogEntry| e.level == Level::Warn;
        assert_eq!(read.iter().map(warn).collect::<Vec<_>>(), [false, false, true, true, false, true, true, true, false]);
        // what is not recognised is shown as it is
        assert_eq!(read[8].msg, "something this monitor has never seen");
    }
}
