//! What the pages draw, and what each event from the feed does to it.

use super::{config::ProverConfig, feed::Event, model::*};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::VecDeque;

const MAX_LOG: usize = 5000;
/// The most ended proofs kept, the oldest forgotten first. The log gives each once.
pub const MAX_PROOFS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Log,
    Proofs,
    Mining,
    Idle,
}

impl Page {
    // the log sits on 2, where the provider monitors have theirs: a key means the same page in every monitor
    pub const ALL: [Page; 5] = [Page::Overview, Page::Log, Page::Proofs, Page::Mining, Page::Idle];
    pub const TITLES: [&'static str; 5] = ["Overview", "Log", "Proofs", "Mining", "Idle"];
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub entry: LogEntry,
    /// Times this line came in a row.
    pub count: u32,
}

/// A proof that ended, as the log told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    pub time: String,
    pub at: Option<u64>,
    pub whose: Whose,
    pub id: String,
    pub outcome: Outcome,
    pub secs: Option<u64>,
    pub note: String,
}

/// What the prover is at now, by its API's last answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doing {
    /// It does not answer, so nothing is known of now.
    Unknown,
    /// A proof a page on this machine asked for: `/health` is busy and the pool has no job here.
    Own,
    /// Busy, and whose proof it is cannot be told: `/mine` does not answer.
    Proving,
    Pool(Job),
    Ceremony,
    Answering(Job),
    Idle,
}

pub struct State {
    pub now: u64,
    /// Per page: rows scrolled from the top (tables), or lines back from the newest (the log).
    pub scroll: [usize; Page::ALL.len()],
    /// Log: warnings only.
    pub only_warn: bool,
    /// Where the prover is asked, as configured.
    pub url: String,

    /// Each answer as last read, and whether the last read of it answered. `None`: never read.
    pub health: Option<Health>,
    pub health_ok: bool,
    pub mining: Option<Mining>,
    pub mining_ok: bool,
    pub helpdesk: Option<HelpDesk>,
    pub helpdesk_ok: bool,
    pub ceremony: Option<Ceremony>,
    pub ceremony_ok: bool,
    /// The last finished proof's stage times. `None` with `timing_ok`: no proof has finished on this machine.
    pub timing: Option<Timing>,
    pub timing_ok: bool,
    /// The last line of the ceremony tool's own log.
    pub ceremony_said: Option<String>,
    /// Whether the unit is asked about at all, and it and the machine's memory as the last read gave them: neither
    /// is kept past a failed read, since what a process held a while ago says nothing of now.
    pub shows_unit: bool,
    pub unit: Option<Unit>,
    pub room: Option<Room>,
    /// Whether the pool is asked at all, its count as last read, and whether the last read answered.
    pub shows_pool: bool,
    pub pool: Option<PoolState>,
    pub pool_ok: bool,

    pub log: VecDeque<LogLine>,
    /// Proofs that ended, oldest first, as far back as the log read reaches.
    pub proofs: VecDeque<Proof>,
    /// How long the prover took to be ready when it last started, and when that was, where the log said.
    pub ready: Option<(u64, Option<u64>)>,
    /// Why the pool last gave no work, and when it said so. Forgotten when it gives some.
    pub no_lease: Option<(String, Option<u64>)>,
    /// Salt shares the pool counted since the prover last started, by the log.
    pub shares: u64,
    /// Pool proofs since the prover last started that were not made or not taken, by the log.
    pub pool_failed: u64,
}

impl State {
    pub fn new(cfg: &ProverConfig, shows_pool: bool) -> Self {
        Self {
            now: 0,
            scroll: [0; Page::ALL.len()],
            only_warn: false,
            url: cfg.url.trim_end_matches('/').to_string(),
            health: None,
            health_ok: false,
            mining: None,
            mining_ok: false,
            helpdesk: None,
            helpdesk_ok: false,
            ceremony: None,
            ceremony_ok: false,
            timing: None,
            timing_ok: false,
            ceremony_said: None,
            shows_unit: !cfg.unit_cmd.is_empty(),
            unit: None,
            room: None,
            shows_pool,
            pool: None,
            pool_ok: false,
            log: VecDeque::new(),
            proofs: VecDeque::new(),
            ready: None,
            no_lease: None,
            shares: 0,
            pool_failed: 0,
        }
    }

    /// The host and port, for the frame: "127.0.0.1:47815".
    pub fn name(&self) -> String {
        self.url.split_once("://").map_or(self.url.as_str(), |(_, host)| host).to_string()
    }

    pub fn tick(&mut self, now: u64) {
        self.now = now;
    }

    pub fn apply(&mut self, ev: Event) {
        /// A failed read keeps the last value and marks its source.
        fn take<T>(slot: &mut Option<T>, ok: &mut bool, read: Option<T>) {
            *ok = read.is_some();
            if read.is_some() {
                *slot = read;
            }
        }
        match ev {
            Event::Log(entry) => self.log_entry(entry),
            Event::Health(h) => take(&mut self.health, &mut self.health_ok, h),
            Event::Mining(m) => take(&mut self.mining, &mut self.mining_ok, m),
            Event::HelpDesk(h) => take(&mut self.helpdesk, &mut self.helpdesk_ok, h),
            Event::Ceremony(c) => take(&mut self.ceremony, &mut self.ceremony_ok, c),
            Event::Timing(t) => {
                self.timing_ok = t.is_some();
                if let Some(t) = t {
                    self.timing = t;
                }
            }
            Event::Pool(p) => take(&mut self.pool, &mut self.pool_ok, p),
            Event::Unit(u) => self.unit = u,
            Event::Room(r) => self.room = r,
            // what the tool said is a note beside the ceremony's state: a failed read leaves the last one
            Event::CeremonySaid(s) => {
                if let Some(s) = s {
                    self.ceremony_said = s;
                }
            }
        }
    }

    fn log_entry(&mut self, entry: LogEntry) {
        match &entry.signal {
            Some(Signal::Ready(secs)) => {
                self.ready = Some((*secs, entry.at));
                // a prover that has started again counts from nothing, and has not asked the pool yet
                (self.shares, self.pool_failed, self.no_lease) = (0, 0, None);
            }
            Some(Signal::Leased(_)) => self.no_lease = None,
            Some(Signal::Ended { whose, id, outcome, secs, note }) => {
                if *whose == Whose::Pool && *outcome == Outcome::Failed {
                    self.pool_failed = self.pool_failed.saturating_add(1);
                }
                if self.proofs.len() == MAX_PROOFS {
                    self.proofs.pop_front();
                }
                self.proofs.push_back(Proof {
                    time: entry.time.clone(),
                    at: entry.at,
                    whose: *whose,
                    id: id.clone(),
                    outcome: *outcome,
                    secs: *secs,
                    note: note.clone(),
                });
            }
            Some(Signal::NoLease(why)) => self.no_lease = Some((why.clone(), entry.at)),
            // each line is what the pool took of one send (its `accepted`), not the prover's running count
            Some(Signal::Shares(n)) => self.shares = self.shares.saturating_add(*n),
            None => {}
        }
        // a line that repeats the one before it is counted, not listed again. Same level only: a warning must not
        // be folded into a quieter line that happens to share its words. A proof's line is never folded: each is a proof.
        if let Some(last) = self.log.back_mut()
            && last.entry.msg == entry.msg
            && last.entry.level == entry.level
            && !matches!(entry.signal, Some(Signal::Ended { .. } | Signal::Shares(_)))
        {
            last.count += 1;
            last.entry = entry;
            return;
        }
        if self.log.len() == MAX_LOG {
            self.log.pop_front();
        }
        self.log.push_back(LogLine { entry, count: 1 });
    }

    /// What the prover is at now. Only from answers the last read gave: an old answer is not what it does now.
    pub fn doing(&self) -> Doing {
        let Some(health) = self.health.as_ref().filter(|_| self.health_ok) else { return Doing::Unknown };
        let mining = self.mining.as_ref().filter(|_| self.mining_ok);
        if let Some(job) = mining.and_then(|m| m.job.clone()) {
            return Doing::Pool(job);
        }
        if health.busy {
            return if mining.is_some() { Doing::Own } else { Doing::Proving };
        }
        if self.ceremony.as_ref().is_some_and(|c| self.ceremony_ok && c.state == "contributing") {
            return Doing::Ceremony;
        }
        match self.helpdesk.as_ref().filter(|_| self.helpdesk_ok).and_then(|h| h.job.clone()) {
            Some(job) => Doing::Answering(job),
            None => Doing::Idle,
        }
    }

    /// How many of the proofs the log read reaches were made, and how many were not.
    pub fn tally(&self) -> (usize, usize) {
        let made = self.proofs.iter().filter(|p| p.outcome == Outcome::Proved).count();
        (made, self.proofs.len() - made)
    }

    pub fn on_key(&mut self, page: Page, k: KeyEvent) {
        // in the log "up" goes back in time, which is further from the newest line
        let back = page == Page::Log;
        let s = &mut self.scroll[page as usize];
        let (older, newer) = (|s: &mut usize, n: usize| *s += n, |s: &mut usize, n: usize| *s = s.saturating_sub(n));
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => (if back { older } else { newer })(s, 1),
            KeyCode::Down | KeyCode::Char('j') => (if back { newer } else { older })(s, 1),
            KeyCode::PageUp => (if back { older } else { newer })(s, 20),
            KeyCode::PageDown => (if back { newer } else { older })(s, 20),
            KeyCode::Char('g') | KeyCode::Home | KeyCode::Char('G') | KeyCode::End => *s = 0,
            KeyCode::Char('w') if page == Page::Log => {
                self.only_warn = !self.only_warn;
                *s = 0;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyModifiers;

    fn state() -> State {
        State::new(&ProverConfig::default(), true)
    }
    fn line(msg: &str, level: Level, signal: Option<Signal>) -> Event {
        Event::Log(LogEntry { signal, ..LogEntry::plain(level, msg) })
    }
    fn ended(whose: Whose, id: &str, outcome: Outcome) -> Option<Signal> {
        Some(Signal::Ended { whose, id: id.into(), outcome, secs: Some(300), note: String::new() })
    }

    #[test]
    fn a_failed_read_keeps_the_last_value_and_marks_the_source() {
        let mut st = state();
        st.apply(Event::Health(Some(Health { queued: 2, ..Default::default() })));
        st.apply(Event::Mining(Some(Mining { proved: 4, ..Default::default() })));
        st.apply(Event::HelpDesk(Some(HelpDesk { served: 7, ..Default::default() })));
        st.apply(Event::Ceremony(Some(Ceremony { state: "idle".into(), ..Default::default() })));
        st.apply(Event::Timing(Some(Some(Timing([1, 2, 3, 4])))));
        st.apply(Event::CeremonySaid(Some(Some("not now".into()))));

        for failed in [Event::Health(None), Event::Mining(None), Event::HelpDesk(None), Event::Ceremony(None), Event::Timing(None), Event::CeremonySaid(None)] {
            st.apply(failed);
        }

        assert_eq!((st.health_ok, st.mining_ok, st.helpdesk_ok, st.ceremony_ok, st.timing_ok), (false, false, false, false, false));
        assert_eq!(
            (st.health.map(|h| h.queued), st.mining.map(|m| m.proved), st.helpdesk.map(|h| h.served), st.ceremony.map(|c| c.state), st.timing),
            (Some(2), Some(4), Some(7), Some("idle".to_string()), Some(Timing([1, 2, 3, 4])))
        );
        assert_eq!(st.ceremony_said.as_deref(), Some("not now"));
    }

    #[test]
    fn times_that_were_read_and_are_gone_are_not_kept_as_the_last_proofs() {
        let mut st = state();
        st.apply(Event::Timing(Some(Some(Timing([1, 2, 3, 4])))));

        st.apply(Event::Timing(Some(None)));

        assert_eq!((st.timing, st.timing_ok), (None, true));
    }

    #[test]
    fn what_it_is_doing_comes_only_from_answers_the_last_read_gave() {
        let job = Job { id: "p1".into(), secs: 10, ..Default::default() };
        let busy = |st: &mut State, busy| st.apply(Event::Health(Some(Health { busy, ..Default::default() })));
        let mine = |st: &mut State, job: Option<Job>| st.apply(Event::Mining(Some(Mining { on: true, job, ..Default::default() })));
        let mut st = state();
        let mut seen = vec![st.doing()];

        busy(&mut st, true);
        seen.push(st.doing());
        mine(&mut st, Some(job.clone()));
        seen.push(st.doing());
        mine(&mut st, None);
        seen.push(st.doing());
        busy(&mut st, false);
        seen.push(st.doing());
        st.apply(Event::Ceremony(Some(Ceremony { on: true, state: "contributing".into(), ..Default::default() })));
        seen.push(st.doing());
        st.apply(Event::Ceremony(None));
        st.apply(Event::HelpDesk(Some(HelpDesk { job: Some(job.clone()), ..Default::default() })));
        seen.push(st.doing());
        // the pool job it had when it last answered is not what it has now
        mine(&mut st, Some(job.clone()));
        st.apply(Event::Health(None));
        seen.push(st.doing());

        assert_eq!(
            seen,
            [Doing::Unknown, Doing::Proving, Doing::Pool(job.clone()), Doing::Own, Doing::Idle, Doing::Ceremony, Doing::Answering(job), Doing::Unknown]
        );
    }

    #[test]
    fn the_log_gives_the_proofs_and_a_prover_that_starts_again_counts_from_nothing() {
        let mut st = state();
        for ev in [
            line("ready in 20 s", Level::Info, Some(Signal::Ready(20))),
            line("the pool leases nothing just now: later", Level::Warn, Some(Signal::NoLease("later".into()))),
            line("3 salt shares counted", Level::Info, Some(Signal::Shares(3))),
            line("3 salt shares counted", Level::Info, Some(Signal::Shares(3))),
            line("pool job p1 not taken", Level::Warn, ended(Whose::Pool, "p1", Outcome::Failed)),
            line("job a done in 300 s", Level::Info, ended(Whose::Own, "a", Outcome::Proved)),
        ] {
            st.apply(ev);
        }
        let before = (st.shares, st.pool_failed, st.no_lease.clone().map(|n| n.0), st.tally(), st.log.len());

        st.apply(line("proving pool job p2", Level::Info, Some(Signal::Leased("p2".into()))));
        let leased = st.no_lease.clone();
        st.apply(line("ready in 21 s", Level::Info, Some(Signal::Ready(21))));

        // shares are never folded into one line: each line is a count of its own
        assert_eq!(before, (6, 1, Some("later".to_string()), (1, 1), 6));
        assert_eq!((leased, st.shares, st.pool_failed, st.ready, st.proofs.len()), (None, 0, 0, Some((21, None)), 2));
    }

    #[test]
    fn a_line_that_repeats_is_counted_and_the_proofs_kept_are_bounded() {
        let mut st = state();

        for _ in 0..3 {
            st.apply(line("the pool leases nothing just now: later", Level::Warn, Some(Signal::NoLease("later".into()))));
        }
        for i in 0..MAX_PROOFS + 5 {
            st.apply(line("job x done in 300 s", Level::Info, ended(Whose::Own, &i.to_string(), Outcome::Proved)));
        }

        assert_eq!((st.log[0].count, st.proofs.len(), st.proofs[0].id.as_str()), (3, MAX_PROOFS, "5"));
    }

    #[test]
    fn in_the_log_up_goes_back_and_on_a_table_it_goes_up() {
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        let mut st = state();

        st.on_key(Page::Log, key(KeyCode::Up));
        st.on_key(Page::Proofs, key(KeyCode::Down));
        st.on_key(Page::Proofs, key(KeyCode::Down));
        st.on_key(Page::Proofs, key(KeyCode::Up));
        st.on_key(Page::Log, key(KeyCode::Char('w')));

        assert_eq!((st.scroll[Page::Log as usize], st.scroll[Page::Proofs as usize], st.only_warn), (0, 1, true));
    }
}
