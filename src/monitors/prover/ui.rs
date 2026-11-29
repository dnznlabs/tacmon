//! Drawing: the header, and one function per page.

use super::{
    model::*,
    state::{Doing, MAX_PROOFS, Page, State},
};
use crate::{
    fmt::{dur, short},
    shell::{
        theme::Theme,
        widgets::{flow, light, panel, table, window},
    },
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Cell, Paragraph, Row, Wrap},
};

fn level_color(l: Level, th: &Theme) -> Color {
    match l {
        Level::Info => th.dim,
        Level::Warn => th.warn,
        Level::Alert => th.bad,
    }
}

fn dash(th: &Theme) -> Span<'static> {
    Span::styled("—", th.dim())
}

/// "5.64 M/s": salts tried a second.
fn rate(per_sec: f64) -> String {
    match per_sec {
        r if r >= 1e6 => format!("{:.2} M/s", r / 1e6),
        r if r >= 1e3 => format!("{:.1} k/s", r / 1e3),
        r => format!("{r:.0} /s"),
    }
}

/// "1.18 GB"
fn bytes(n: u64) -> String {
    match n {
        n if n >= 1_000_000_000 => format!("{:.2} GB", n as f64 / 1e9),
        n if n >= 1_000_000 => format!("{:.0} MB", n as f64 / 1e6),
        n => format!("{n} B"),
    }
}

/// "23.5 GiB": memory, counted in powers of two as `free` and `systemctl` do, and labelled so beside a download in GB.
fn mem(n: u64) -> String {
    format!("{:.1} GiB", n as f64 / f64::from(1u32 << 30))
}

/// "●●●○ wrap": how far through the four stages a proof is. A stage this does not know is named as it is.
fn stage(job: &Job, th: &Theme) -> Vec<Span<'static>> {
    let Some(name) = &job.stage else { return vec![] };
    match STAGES.iter().position(|s| s == name) {
        Some(i) => {
            vec![Span::styled(format!("{}{}", "●".repeat(i + 1), "○".repeat(STAGES.len() - i - 1)), Style::new().fg(th.accent)), Span::raw(format!(" {name}"))]
        }
        None => vec![Span::raw(name.clone())],
    }
}

/// How long a job has run and what is left of it.
fn clock(job: &Job, th: &Theme) -> Span<'static> {
    let left = job.eta.map_or_else(String::new, |eta| format!(" · about {} left", dur(eta)));
    Span::styled(format!(" · {} in{left}", dur(job.secs)), th.dim())
}

fn doing(st: &State, th: &Theme) -> Vec<Span<'static>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    match st.doing() {
        Doing::Unknown => vec![dash(th)],
        Doing::Own => vec![Span::styled("a proof of your own", bold.fg(th.accent)), Span::styled(" (a page on this machine asked for it)", th.dim())],
        Doing::Proving => vec![Span::styled("a proof", bold.fg(th.accent)), Span::styled(" (whose is not known: /mine does not answer)", th.dim())],
        Doing::Pool(job) => {
            let mut spans = vec![Span::styled(format!("pool job {}", short(&job.id, 8, 4)), bold.fg(th.accent)), Span::raw("  ")];
            spans.extend(stage(&job, th));
            spans.push(clock(&job, th));
            spans
        }
        Doing::Ceremony => vec![Span::styled("its turn in the ceremony", bold.fg(th.accent))],
        Doing::Answering(job) => vec![Span::styled(format!("a help desk question {}", short(&job.id, 8, 4)), bold.fg(th.accent)), clock(&job, th)],
        Doing::Idle => vec![Span::styled("nothing: it is ready", th.dim())],
    }
}

/// The salt grinding in a few words: whether it runs, and if not why.
fn grinding(s: &Salt, th: &Theme) -> Span<'static> {
    match (&s.paused_for, s.on) {
        (Some(why), _) => Span::styled(format!("paused: {why}"), Style::new().fg(th.warn)),
        (None, true) => Span::styled(rate(s.rate), Style::new().fg(th.good)),
        (None, false) => Span::styled("off", th.dim()),
    }
}

fn desk_word(h: &HelpDesk, th: &Theme) -> Span<'static> {
    let fetch = h.fetch.as_ref();
    match () {
        () if !h.on => Span::styled("off", th.dim()),
        () if h.job.is_some() => Span::styled("answering", Style::new().fg(th.accent)),
        () if h.model_running => Span::styled("model running", Style::new().fg(th.good)),
        () if h.installed => Span::styled("on, model stopped", Style::new().fg(th.good)),
        () if fetch.is_some_and(|f| f.fetching) => Span::styled("getting the model", Style::new().fg(th.accent)),
        () if fetch.is_some_and(|f| !f.error.is_empty()) => Span::styled("on, cannot get the model", Style::new().fg(th.warn)),
        () => Span::styled("on, no model", Style::new().fg(th.warn)),
    }
}

fn ceremony_word(c: &Ceremony, th: &Theme) -> Span<'static> {
    match () {
        () if c.receipt.is_some() => Span::styled("contributed", Style::new().fg(th.good)),
        () if !c.on => Span::styled("off", th.dim()),
        () if c.state == "idle" => Span::styled("on, waiting", th.dim()),
        () => Span::styled(c.state.clone(), Style::new().fg(th.accent)),
    }
}

/// The header at this width: what the prover is at, then its side jobs. Each starts its own line and takes more
/// lines on a narrow terminal.
pub fn header_lines(st: &State, th: &Theme, width: u16) -> Vec<Line<'static>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let label = |s: &'static str| Span::styled(s, th.dim());
    let health = st.health.as_ref().filter(|_| st.health_ok);
    let mining = st.mining.as_ref().filter(|_| st.mining_ok);

    let mut now = vec![vec![
        light(Some(st.health_ok), th),
        Span::raw(" "),
        if st.health_ok { Span::styled("answering", bold) } else { Span::styled(format!("the prover does not answer on {}", st.url), Style::new().fg(th.bad)) },
    ]];
    let mut at = vec![label("│  now ")];
    at.extend(doing(st, th));
    now.push(at);
    // a figure nothing has given is a dash, never a zero
    now.push(vec![label("│  waiting "), health.map_or_else(|| dash(th), |h| Span::styled(h.queued.to_string(), bold)), label(" of your own")]);

    let jobs = vec![
        vec![
            Span::styled("mining  ", bold),
            match mining {
                Some(m) if m.on => Span::styled("on", Style::new().fg(th.good)),
                Some(_) => Span::styled("off", th.dim()),
                None => Span::styled("?", th.dim()),
            },
        ],
        vec![label("proved "), mining.map_or_else(|| dash(th), |m| Span::styled(m.proved.to_string(), bold)), label(" this run")],
        vec![label("salts "), mining.and_then(|m| m.salt.as_ref()).map_or_else(|| dash(th), |s| grinding(s, th))],
        vec![label("│  help desk "), st.helpdesk.as_ref().filter(|_| st.helpdesk_ok).map_or_else(|| dash(th), |h| desk_word(h, th))],
        vec![label("│  ceremony "), st.ceremony.as_ref().filter(|_| st.ceremony_ok).map_or_else(|| dash(th), |c| ceremony_word(c, th))],
    ];
    [now, jobs].into_iter().flat_map(|row| flow(row, width)).collect()
}

pub fn header(f: &mut Frame, area: Rect, st: &State, th: &Theme) {
    f.render_widget(Paragraph::new(header_lines(st, th, area.width)), area);
}

pub fn page(f: &mut Frame, area: Rect, page: Page, st: &State, th: &Theme) {
    match page {
        Page::Overview => overview(f, area, st, th),
        Page::Proofs => proofs(f, area, st, th),
        Page::Mining => mining(f, area, st, th),
        Page::Idle => idle(f, area, st, th),
        Page::Log => log(f, area, st, th, true),
    }
}

/// One line of a pane: what it is about, then what is known of it.
fn kv(label: &'static str, value: Vec<Span<'static>>, th: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled(format!(" {label:<14}"), th.dim())];
    spans.extend(value);
    Line::from(spans)
}

/// A pane's title, saying so when what it shows is not from the last read.
fn titled(name: &str, ok: bool, ever: bool, path: &str) -> String {
    match (ok, ever) {
        (true, _) => format!(" {name} "),
        (false, true) => format!(" {name} · {path} does not answer: its last answer is shown "),
        (false, false) => format!(" {name} · {path} has not answered "),
    }
}

fn ago(st: &State, at: Option<u64>) -> String {
    at.map_or_else(String::new, |at| format!("{} ago", dur(st.now.saturating_sub(at))))
}

fn on_off(on: bool, th: &Theme) -> Span<'static> {
    if on { Span::styled("on", Style::new().fg(th.good)) } else { Span::styled("off", th.dim()) }
}

fn status_lines(st: &State, th: &Theme) -> Vec<Line<'static>> {
    let plain = |s: String| Span::raw(s);
    let dim = |s: String| Span::styled(s, th.dim());
    let mut daemon = vec![light(Some(st.health_ok), th)];
    daemon.push(if st.health_ok {
        plain(format!(" answering on {}", st.url))
    } else {
        Span::styled(format!(" does not answer on {}", st.url), Style::new().fg(th.bad))
    });
    if let Some((secs, at)) = st.ready {
        let when = if at.is_some() { format!(" {}", ago(st, at)) } else { String::new() };
        daemon.push(dim(format!("  · started{when}, ready in {} (log)", dur(secs))));
    }
    // the key and the hashing are what the prover started with: they stay true while it does not answer, and are marked
    let program = match &st.health {
        Some(h) => vec![
            plain(format!("key {}", short(&h.vkey, 10, 6))),
            dim(format!(" · leaf hashing on {}{}", h.gpu.as_deref().unwrap_or("the CPU"), if st.health_ok { "" } else { " · as last read" })),
        ],
        None => vec![dash(th)],
    };
    let waiting = match st.health.as_ref().filter(|_| st.health_ok) {
        Some(h) => vec![plain(h.queued.to_string()), dim(" of your own proofs behind it".into())],
        None => vec![dash(th)],
    };
    let last = match (st.timing, st.timing_ok) {
        (Some(t), ok) => {
            let stages = STAGES.iter().zip(t.0).map(|(s, secs)| format!("{s} {}", dur(secs))).collect::<Vec<_>>().join(" · ");
            vec![
                plain(format!("{} in all", dur(t.total()))),
                dim(format!("  ({stages}){}", if ok { "" } else { " · timing.json cannot be read: as last read" })),
            ]
        }
        (None, true) => vec![dim("no proof has finished on this machine yet".into())],
        (None, false) => vec![dash(th), dim("  (timing.json has not been read)".into())],
    };
    let mine = match st.mining.as_ref().filter(|_| st.mining_ok) {
        Some(m) => {
            let mut spans = vec![on_off(m.on, th), dim(format!(" · {} proved this run · salts ", m.proved))];
            spans.push(m.salt.as_ref().map_or_else(|| dash(th), |s| grinding(s, th)));
            spans
        }
        None => vec![dash(th)],
    };
    let side = vec![
        dim("help desk ".into()),
        st.helpdesk.as_ref().filter(|_| st.helpdesk_ok).map_or_else(|| dash(th), |h| desk_word(h, th)),
        dim(" · ceremony ".into()),
        st.ceremony.as_ref().filter(|_| st.ceremony_ok).map_or_else(|| dash(th), |c| ceremony_word(c, th)),
    ];
    let mut lines = vec![
        kv("prover", daemon, th),
        kv("program", program, th),
        kv("now", doing(st, th), th),
        kv("waiting", waiting, th),
        kv("a proof took", last, th),
        kv("mining", mine, th),
        kv("idle work", side, th),
    ];
    if st.shows_unit {
        let unit = match &st.unit {
            Some(u) => {
                let parts = [
                    u.memory.map(|m| format!("{} held", mem(m))),
                    u.peak.map(|p| format!("{} at most", mem(p))),
                    u.cpu_secs.map(|s| format!("{} of processor", dur(s))),
                    u.restarts.map(|n| format!("started again {n} times")),
                ];
                let rest: Vec<String> = parts.into_iter().flatten().collect();
                vec![
                    Span::styled(u.state.clone(), Style::new().fg(if u.state == "active" { th.good } else { th.bad })),
                    dim(if rest.is_empty() { String::new() } else { format!(" · {}", rest.join(" · ")) }),
                ]
            }
            None => vec![dash(th), dim("  (unit_cmd has given no answer)".into())],
        };
        lines.push(kv("the unit", unit, th));
    }
    let room = match st.room {
        Some(r) => vec![
            // under a tenth free, the next proof or the ceremony's turn has nowhere to go
            Span::styled(format!("{} free", mem(r.available)), Style::new().fg(if r.available < r.total / 10 { th.warn } else { Color::Reset })),
            dim(format!(" of {}", mem(r.total))),
            dim(if r.total < CEREMONY_RAM { " · under the 16 GiB the ceremony asks for".into() } else { String::new() }),
        ],
        None => vec![dash(th), dim("  (the machine's memory cannot be read here)".into())],
    };
    lines.push(kv("the machine", room, th));
    lines
}

fn proof_rows(st: &State, th: &Theme, whose: Option<Whose>) -> Vec<Row<'static>> {
    // newest first: the one that just ended is the one looked for
    st.proofs
        .iter()
        .rev()
        .filter(|p| whose.is_none_or(|w| p.whose == w))
        .map(|p| {
            let result = match p.outcome {
                Outcome::Proved => Cell::from("● proved").style(Style::new().fg(th.good)),
                Outcome::Failed => Cell::from("✕ failed").style(Style::new().fg(th.bad)),
            };
            Row::new(vec![
                Cell::from(p.time.clone()).style(th.dim()),
                Cell::from(ago(st, p.at)),
                Cell::from(if p.whose == Whose::Own { "yours" } else { "pool" }).style(if p.whose == Whose::Own {
                    Style::new().fg(th.accent)
                } else {
                    th.dim()
                }),
                Cell::from(short(&p.id, 8, 4)),
                result,
                Cell::from(p.secs.map_or_else(|| "—".to_string(), dur)),
                Cell::from(p.note.clone()).style(th.dim()),
            ])
        })
        .collect()
}

/// What the prover asks the machine to have before it takes its turn in the ceremony (its `MIN_RAM`).
const CEREMONY_RAM: u64 = 15 << 30;

const PROOF_HEAD: [&str; 7] = ["ENDED", "AGO", "WHOSE", "JOB", "RESULT", "TOOK", "WHAT CAME OF IT"];
const PROOF_WIDTHS: [Constraint; 7] = [
    Constraint::Length(8),
    Constraint::Length(10),
    Constraint::Length(5),
    Constraint::Length(13),
    Constraint::Length(8),
    Constraint::Length(6),
    Constraint::Fill(1),
];

/// The prover in full, then the latest warnings: the proofs have a page of their own, so neither crowds the other
/// out of a short terminal.
fn overview(f: &mut Frame, area: Rect, st: &State, th: &Theme) {
    let lines = status_lines(st, th);
    let [top, bottom] =
        Layout::vertical([Constraint::Length(u16::try_from(lines.len()).unwrap_or(u16::MAX).saturating_add(2)), Constraint::Fill(1)]).areas(area);
    f.render_widget(Paragraph::new(lines).block(panel(" Prover ".into(), th)), top);
    log(f, bottom, st, th, false);
}

fn proofs(f: &mut Frame, area: Rect, st: &State, th: &Theme) {
    let (made, failed) = st.tally();
    // the prover keeps no list of what it proved: the log is the only record, and only as far back as it is read
    let title = format!(" Proofs · {made} proved · {failed} failed · by the log, the latest {MAX_PROOFS} ");
    f.render_widget(table(title, &PROOF_HEAD, window(proof_rows(st, th, None), st.scroll[Page::Proofs as usize]), &PROOF_WIDTHS, th), area);
}

/// The pool's own count of every prover's work: why there is, or is not, a job to be had. Two lines, since one
/// would not fit the pane.
fn at_large(st: &State, th: &Theme) -> Vec<Line<'static>> {
    let dim = |s: String| Span::styled(s, th.dim());
    match (st.shows_pool, st.pool) {
        (false, _) => vec![kv("the pool has", vec![dim("not asked: pool_api is not set".into())], th)],
        (true, None) => vec![kv("the pool has", vec![dash(th), dim("  (the pool has not answered)".into())], th)],
        (true, Some(p)) => {
            let oldest = if p.queued > 0 { format!(", the oldest for {}", dur(p.oldest_queued_secs)) } else { String::new() };
            let stale = if st.pool_ok { "" } else { "  (as last read)" };
            vec![
                kv("the pool has", vec![Span::raw(format!("{} waiting{oldest} · {} being proved", p.queued, p.leased)), dim(stale.into())], th),
                kv("today", vec![Span::raw(format!("{} proved by {} provers", p.done_today, p.miners_today)), dim(" (all of the pool)".into())], th),
            ]
        }
    }
}

fn mining(f: &mut Frame, area: Rect, st: &State, th: &Theme) {
    let plain = |s: String| Span::raw(s);
    let dim = |s: String| Span::styled(s, th.dim());
    let unread = || vec![Line::from(Span::styled(" nothing to show: the prover has not answered /mine", th.dim()))];
    let fresh = st.mining.as_ref().filter(|_| st.mining_ok);

    let pool = st.mining.as_ref().map_or_else(unread, |m| {
        let now = match fresh.map(|m| &m.job) {
            Some(Some(job)) => {
                let mut spans = vec![plain(format!("{}  ", short(&job.id, 8, 4)))];
                spans.extend(stage(job, th));
                spans.push(clock(job, th));
                spans
            }
            Some(None) => vec![dim("no pool job".into())],
            None => vec![dash(th)],
        };
        let said = match &st.no_lease {
            Some((why, at)) => {
                let when = at.map_or_else(|| "log".to_string(), |_| format!("{} · log", ago(st, *at)));
                vec![Span::styled(format!("no work: {why}"), Style::new().fg(th.warn)), dim(format!("  ({when})"))]
            }
            None => vec![dim("no refusal in the log since it last started or gave work".into())],
        };
        vec![
            kv("mining", vec![on_off(m.on, th)], th),
            kv("points go to", if m.miner.is_empty() { vec![dash(th)] } else { vec![plain(m.miner.clone())] }, th),
            kv("now", now, th),
            kv("this run", vec![plain(format!("{} proved", m.proved)), dim(format!(" · {} not made or not taken (log)", st.pool_failed))], th),
            kv("the pool said", said, th),
        ]
        .into_iter()
        .chain(at_large(st, th))
        .collect()
    });

    let salts = st.mining.as_ref().map_or_else(unread, |m| {
        let Some(s) = &m.salt else { return vec![Line::from(Span::styled(" /mine says nothing of the salts", th.dim()))] };
        let today = if s.today.is_empty() {
            vec![dash(th), dim("  (the pool has counted none for this run today)".into())]
        } else {
            vec![plain(s.today.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" · ")), dim("  (the pool's count)".into())]
        };
        vec![
            kv(
                "grinding",
                vec![match (&s.paused_for, s.on) {
                    (Some(why), _) => Span::styled(format!("paused: {why}"), Style::new().fg(th.warn)),
                    (None, true) => Span::styled("yes", Style::new().fg(th.good)),
                    (None, false) => Span::styled("off", th.dim()),
                }],
                th,
            ),
            kv("rate", vec![plain(rate(s.rate))], th),
            kv(
                "on",
                vec![plain(format!("{} threads", s.threads)), dim(if s.background { ", at the lowest priority" } else { ", at normal priority" }.into())],
                th,
            ),
            kv("a share is", vec![plain(format!("{} zero bits or more", s.min_bits)), dim(format!(" · {} scheme", s.scheme))], th),
            kv("today", today, th),
            kv("this run", vec![plain(format!("{} shares counted", st.shares)), dim(" (log)".into())], th),
        ]
    });

    let tall = u16::try_from(pool.len().max(salts.len())).unwrap_or(u16::MAX).saturating_add(2);
    let [top, bottom] = Layout::vertical([Constraint::Length(tall), Constraint::Fill(1)]).areas(area);
    let [left, right] = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(top);
    f.render_widget(Paragraph::new(pool).block(panel(titled("Proof pool", st.mining_ok, st.mining.is_some(), "/mine"), th)), left);
    f.render_widget(Paragraph::new(salts).block(panel(titled("Salt grinding", st.mining_ok, st.mining.is_some(), "/mine"), th)), right);
    let rows = window(proof_rows(st, th, Some(Whose::Pool)), st.scroll[Page::Mining as usize]);
    f.render_widget(table(format!(" Pool proofs · by the log, of the latest {MAX_PROOFS} "), &PROOF_HEAD, rows, &PROOF_WIDTHS, th), bottom);
}

fn idle(f: &mut Frame, area: Rect, st: &State, th: &Theme) {
    let plain = |s: String| Span::raw(s);
    let dim = |s: String| Span::styled(s, th.dim());
    let warn = |s: String| Span::styled(s, Style::new().fg(th.warn));

    let desk = st.helpdesk.as_ref().map_or_else(
        || vec![Line::from(dim(" nothing to show: the prover has not answered /helpdesk".into()))],
        |h| {
            let model = match (&h.fetch, h.installed) {
                (_, true) => {
                    vec![plain("installed".into()), dim(if h.model_running { " · running" } else { " · stopped until there is a question to answer" }.into())]
                }
                (Some(f), false) if f.fetching => {
                    // a share of a download whose size is not known is not a share
                    let share = if f.total == 0 { String::new() } else { format!(" ({}%)", (u128::from(f.fetched) * 100 / u128::from(f.total)).min(100)) };
                    vec![Span::styled("on its way", Style::new().fg(th.accent)), plain(format!(" · {} of {}{share}", bytes(f.fetched), bytes(f.total)))]
                }
                (Some(f), false) if !f.error.is_empty() => {
                    vec![warn("not installed".into()), dim(format!(" · {} of {} here", bytes(f.fetched), bytes(f.total)))]
                }
                (Some(f), false) => {
                    vec![warn("not installed".into()), dim(format!(" · {} of {} here · no fetch is running", bytes(f.fetched), bytes(f.total)))]
                }
                (None, false) => vec![warn("not installed".into()), dim(" · this prover is set never to fetch it".into())],
            };
            let mut lines = vec![
                kv("switched", vec![on_off(h.on, th)], th),
                kv("the desk", if h.api.is_empty() { vec![dash(th)] } else { vec![plain(h.api.clone())] }, th),
                kv("the model", model, th),
            ];
            if let Some(why) = h.fetch.as_ref().map(|f| &f.error).filter(|e| !e.is_empty()) {
                lines.push(kv("it said", vec![warn(why.clone())], th));
            }
            lines.push(kv(
                "answering",
                h.job.as_ref().map_or_else(|| vec![dim("no question now".into())], |j| vec![plain(short(&j.id, 8, 4)), clock(j, th)]),
                th,
            ));
            lines.push(kv("answered", vec![plain(h.served.to_string()), dim(" this run".into())], th));
            lines.push(kv(
                "answers when",
                vec![dim(format!("the machine has sat idle for {}, on the charger, with no proof under way", dur(h.idle_secs_needed)))],
                th,
            ));
            lines
        },
    );

    let ceremony = st.ceremony.as_ref().map_or_else(
        || vec![Line::from(dim(" nothing to show: the prover has not answered /ceremony".into()))],
        |c| {
            let state = match c.receipt {
                Some(_) => Span::styled("done", Style::new().fg(th.good)),
                None if c.state == "idle" => dim("idle".into()),
                None => Span::styled(c.state.clone(), Style::new().fg(th.accent)),
            };
            let mut lines = vec![kv("switched", vec![on_off(c.on, th)], th), kv("state", vec![state], th)];
            match c.receipt {
                Some(Some(index)) => lines.push(kv("receipt", vec![Span::styled(format!("accepted as phase2-{index}"), Style::new().fg(th.good))], th)),
                Some(None) => lines.push(kv("receipt", vec![Span::styled("accepted", Style::new().fg(th.good))], th)),
                None => {}
            }
            if !c.error.is_empty() {
                lines.push(kv("not now", vec![warn(c.error.clone())], th));
            }
            // the reason the prover gives is often only "see ceremony/log": this is that log's last word
            if let Some(said) = st.ceremony_said.as_ref().filter(|_| c.receipt.is_none()) {
                lines.push(kv("its tool said", vec![plain(said.clone()), dim("  (ceremony/log)".into())], th));
            }
            lines.push(kv("it runs", vec![dim("once, while mining, with about 16 GB of memory and 3 GB of disk free, on the charger".into())], th));
            lines
        },
    );

    // one above the other: both carry whole sentences, which a half-width pane would break
    let tall = u16::try_from(desk.len()).unwrap_or(u16::MAX).saturating_add(3);
    let [top, bottom] = Layout::vertical([Constraint::Length(tall), Constraint::Fill(1)]).areas(area);
    let pane = |lines, title| Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel(title, th));
    f.render_widget(pane(desk, titled("Help desk", st.helpdesk_ok, st.helpdesk.is_some(), "/helpdesk")), top);
    f.render_widget(pane(ceremony, titled("Ceremony", st.ceremony_ok, st.ceremony.is_some(), "/ceremony")), bottom);
}

/// The log as a feed. `full` is the page (scrolls, filters); otherwise the Overview page's pane of the latest warnings.
fn log(f: &mut Frame, area: Rect, st: &State, th: &Theme, full: bool) {
    let only_warn = if full { st.only_warn } else { true };
    let lines: Vec<_> = st.log.iter().filter(|l| !only_warn || l.entry.level != Level::Info).collect();
    let height = area.height.saturating_sub(2) as usize;
    let back = if full { st.scroll[Page::Log as usize].min(lines.len().saturating_sub(height)) } else { 0 };
    let end = lines.len() - back;
    let text: Vec<Line> = lines[end.saturating_sub(height)..end]
        .iter()
        .map(|l| {
            let (e, c) = (&l.entry, level_color(l.entry.level, th));
            let mark = match e.level {
                Level::Info => "· ",
                Level::Warn => "▲ ",
                Level::Alert => "✖ ",
            };
            let mut spans = vec![
                Span::styled(format!("{} ", e.time), th.dim()),
                Span::styled(mark, Style::new().fg(c)),
                Span::styled(e.msg.clone(), if e.level == Level::Info { Style::new() } else { Style::new().fg(c) }),
            ];
            if l.count > 1 {
                spans.push(Span::styled(format!(" ×{}", l.count), Style::new().fg(th.accent)));
            }
            Line::from(spans)
        })
        .collect();
    let filter = if only_warn { " · warnings only" } else { "" };
    let title = match (full, back) {
        (false, _) => " Warnings ".to_string(),
        (true, 0) => format!(" Log{filter} · following "),
        (true, b) => format!(" Log{filter} · {b} lines back "),
    };
    f.render_widget(Paragraph::new(text).block(panel(title, th)), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::ThemeConfig,
        monitors::prover::{config::ProverConfig, feed::Event},
    };
    use ratatui::{Terminal, backend::TestBackend};

    fn theme() -> Theme {
        Theme::from_config(&ThemeConfig::default())
    }
    fn text(lines: &[Line]) -> String {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    fn drawn(st: &State, p: Page) -> String {
        let mut term = Terminal::new(TestBackend::new(150, 40)).expect("a terminal");
        term.draw(|f| page(f, f.area(), p, st, &theme())).expect("a draw");
        let buf = term.backend().buffer();
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    fn state() -> State {
        let mut st = State::new(&ProverConfig { url: "http://prover.test".into(), ..Default::default() }, true);
        st.tick(10_000);
        st
    }
    fn salt() -> Salt {
        Salt { on: true, rate: 5_640_000.0, min_bits: 32, scheme: "market".into(), threads: 2, background: true, ..Default::default() }
    }
    fn job() -> Job {
        Job { id: "7c41d09e".into(), secs: 246, stage: Some("wrap".into()), eta: Some(71) }
    }

    #[test]
    fn with_nothing_read_every_figure_is_a_dash_and_never_a_zero() {
        let st = state();

        let (head, pages) = (text(&header_lines(&st, &theme(), 200)), [Page::Overview, Page::Mining, Page::Idle].map(|p| drawn(&st, p)));

        assert!(
            head.contains("the prover does not answer on http://prover.test") && head.contains("now —") && head.contains("waiting — of your own"),
            "{head}"
        );
        assert!(head.contains("mining  ?") && head.contains("proved — this run") && head.contains("salts —") && head.contains("ceremony —"), "{head}");
        assert!(!head.contains('0'), "{head}");
        assert!(pages[0].contains("does not answer on http://prover.test") && pages[0].contains("timing.json has not been read"), "{}", pages[0]);
        assert!(
            pages[1].contains("/mine has not answered") && pages[2].contains("/helpdesk has not answered") && pages[2].contains("/ceremony has not answered")
        );
        // the count of proofs is the log's, and a log with none in it has none
        assert!(!pages.iter().any(|p| p.replace("0 proved · 0 failed", "").contains(" 0 ")), "{pages:?}");
    }

    #[test]
    fn a_pool_proof_under_way_shows_its_stage_and_what_is_left_of_it() {
        let mut st = state();
        st.apply(Event::Health(Some(Health { busy: true, queued: 1, vkey: format!("0x{}", "ab".repeat(32)), gpu: None })));
        st.apply(Event::Mining(Some(Mining {
            on: true,
            miner: "0xminer".into(),
            job: Some(job()),
            proved: 3,
            salt: Some(Salt { paused_for: Some("proving".into()), ..salt() }),
        })));
        st.apply(Event::Timing(Some(Some(Timing([92, 34, 131, 58])))));

        let (head, status, mining) = (text(&header_lines(&st, &theme(), 200)), drawn(&st, Page::Overview), drawn(&st, Page::Mining));

        assert!(head.contains("now pool job 7c41d09e  ●●●○ wrap · 4m06s in · about 1m11s left") && head.contains("waiting 1 of your own"), "{head}");
        assert!(head.contains("proved 3 this run") && head.contains("salts paused: proving"), "{head}");
        assert!(status.contains("5m15s in all") && status.contains("core 1m32s · shrink 34s · wrap 2m11s · groth16 58s"), "{status}");
        assert!(status.contains("key 0xabababab…ababab") && status.contains("leaf hashing on the CPU"), "{status}");
        assert!(mining.contains("0xminer") && mining.contains("7c41d09e  ●●●○ wrap") && mining.contains("32 zero bits or more"), "{mining}");
    }

    #[test]
    fn a_busy_prover_with_no_pool_job_is_on_a_proof_of_the_owners_and_an_idle_one_grinds() {
        let mut st = state();
        st.apply(Event::Mining(Some(Mining { on: true, salt: Some(salt()), ..Default::default() })));
        st.apply(Event::Health(Some(Health { busy: true, ..Default::default() })));
        let own = text(&header_lines(&st, &theme(), 200));

        st.apply(Event::Health(Some(Health::default())));
        let idle = text(&header_lines(&st, &theme(), 200));

        assert!(own.contains("now a proof of your own"), "{own}");
        assert!(idle.contains("now nothing: it is ready") && idle.contains("salts 5.64 M/s"), "{idle}");
    }

    #[test]
    fn a_prover_that_stops_answering_says_so_and_what_it_was_doing_is_not_drawn_as_now() {
        let mut st = state();
        st.apply(Event::Health(Some(Health { busy: true, queued: 2, vkey: "0xkey".into(), gpu: None })));
        st.apply(Event::Mining(Some(Mining { on: true, job: Some(job()), proved: 3, salt: Some(salt()), ..Default::default() })));
        st.apply(Event::HelpDesk(Some(HelpDesk { on: true, ..Default::default() })));

        for gone in [Event::Health(None), Event::Mining(None), Event::HelpDesk(None)] {
            st.apply(gone);
        }

        let (head, status, mining, idle) =
            (text(&header_lines(&st, &theme(), 200)), drawn(&st, Page::Overview), drawn(&st, Page::Mining), drawn(&st, Page::Idle));
        assert!(head.contains("does not answer") && head.contains("now —") && head.contains("proved — this run") && head.contains("help desk —"), "{head}");
        assert!(!head.contains("7c41d09e") && !status.contains("7c41d09e"), "{head}\n{status}");
        assert!(status.contains("key 0xkey") && status.contains("as last read"), "{status}");
        assert!(mining.contains("/mine does not answer: its last answer is shown") && !mining.contains("●●●○"), "{mining}");
        assert!(idle.contains("/helpdesk does not answer: its last answer is shown"), "{idle}");
    }

    #[test]
    fn the_unit_and_the_machines_memory_are_drawn_and_neither_outlives_a_failed_read() {
        let mut st = state();
        st.apply(Event::Unit(Some(Unit { state: "active".into(), memory: Some(6 << 30), peak: None, cpu_secs: Some(7546), restarts: Some(2) })));
        st.apply(Event::Room(Some(Room { total: 8 << 30, available: 1 << 29 })));
        let read = drawn(&st, Page::Overview);

        st.apply(Event::Unit(None));
        st.apply(Event::Room(None));
        let gone = drawn(&st, Page::Overview);
        st.shows_unit = false;
        let unasked = drawn(&st, Page::Overview);

        assert!(read.contains("active · 6.0 GiB held · 2h05m of processor · started again 2 times"), "{read}");
        assert!(read.contains("0.5 GiB free of 8.0 GiB · under the 16 GiB the ceremony asks for"), "{read}");
        assert!(gone.contains("unit_cmd has given no answer") && gone.contains("the machine's memory cannot be read") && !gone.contains("6.0 GiB"), "{gone}");
        assert!(!unasked.contains("the unit"), "{unasked}");
    }

    #[test]
    fn the_idle_page_says_why_the_model_is_not_here_and_what_the_ceremony_tool_last_said() {
        let mut st = state();
        let fetch = Fetch { fetching: false, fetched: 0, total: 2_740_937_888, error: "no build for this machine".into() };
        st.apply(Event::HelpDesk(Some(HelpDesk {
            on: true,
            api: "https://desk.example".into(),
            idle_secs_needed: 300,
            fetch: Some(fetch.clone()),
            ..Default::default()
        })));
        st.apply(Event::Ceremony(Some(Ceremony { on: true, state: "idle".into(), error: "see ceremony/log".into(), receipt: None })));
        st.apply(Event::CeremonySaid(Some(Some("could not join the queue".into()))));
        let failing = drawn(&st, Page::Idle);

        st.apply(Event::HelpDesk(Some(HelpDesk {
            on: true,
            fetch: Some(Fetch { fetching: true, fetched: 1_370_468_944, error: String::new(), ..fetch }),
            ..Default::default()
        })));
        st.apply(Event::Ceremony(Some(Ceremony { on: true, state: "done".into(), error: String::new(), receipt: Some(Some(41)) })));
        let (later, head) = (drawn(&st, Page::Idle), text(&header_lines(&st, &theme(), 200)));

        assert!(failing.contains("https://desk.example") && failing.contains("not installed") && failing.contains("no build for this machine"), "{failing}");
        assert!(failing.contains("see ceremony/log") && failing.contains("could not join the queue") && failing.contains("sat idle for 5m00s"), "{failing}");
        assert!(
            later.contains("on its way · 1.37 GB of 2.74 GB (50%)") && later.contains("accepted as phase2-41") && !later.contains("could not join"),
            "{later}"
        );
        assert!(head.contains("help desk getting the model") && head.contains("ceremony contributed"), "{head}");
    }

    #[test]
    fn the_proofs_are_listed_newest_first_and_the_mining_page_keeps_the_pools() {
        let mut st = state();
        let ended = |at: u64, whose, id: &str, outcome, secs, note: &str| {
            let signal = Some(Signal::Ended { whose, id: id.into(), outcome, secs, note: note.into() });
            Event::Log(LogEntry { time: "01:02:03".into(), at: Some(at), level: Level::Info, msg: format!("ended {id}"), signal })
        };
        st.apply(ended(9_000, Whose::Pool, "poolone", Outcome::Proved, Some(318), "10 points"));
        st.apply(ended(9_400, Whose::Own, "ownproof", Outcome::Proved, Some(309), ""));
        st.apply(ended(9_700, Whose::Pool, "pooltwo", Outcome::Failed, None, "not taken: the lease ran out"));
        st.apply(Event::Log(LogEntry {
            signal: Some(Signal::NoLease("come back tomorrow".into())),
            at: Some(9_940),
            ..LogEntry::plain(Level::Warn, "no work")
        }));
        st.apply(Event::Mining(Some(Mining { on: true, ..Default::default() })));

        let (status, mining, overview) = (drawn(&st, Page::Proofs), drawn(&st, Page::Mining), drawn(&st, Page::Overview));

        assert!(status.contains("Proofs · 2 proved · 1 failed"), "{status}");
        let at = |s: &str, what: &str| s.find(what).unwrap_or_else(|| panic!("{what} is not drawn in\n{s}"));
        assert!(at(&status, "pooltwo") < at(&status, "ownproof") && at(&status, "ownproof") < at(&status, "poolone"), "{status}");
        assert!(status.contains("5m00s ago") && status.contains("yours") && status.contains("✕ failed") && status.contains("not taken: the lease ran out"));
        // the warnings sit under the prover on the first page, and the proofs are not there
        assert!(overview.contains("▲ no work") && !overview.contains("poolone") && !status.contains("▲ no work"), "{overview}");
        assert!(mining.contains("poolone") && mining.contains("pooltwo") && !mining.contains("ownproof"), "{mining}");
        assert!(
            mining.contains("no work: come back tomorrow") && mining.contains("(1m00s ago · log)") && mining.contains("1 not made or not taken"),
            "{mining}"
        );
    }

    #[test]
    fn the_pool_at_large_is_shown_only_where_it_is_asked_and_an_old_count_says_so() {
        let mut st = state();
        st.apply(Event::Mining(Some(Mining { on: true, ..Default::default() })));
        let silent = drawn(&st, Page::Mining);

        st.apply(Event::Pool(Some(PoolState { queued: 4, leased: 2, oldest_queued_secs: 95, done_today: 1109, miners_today: 407 })));
        st.apply(Event::Pool(None));
        let asked = drawn(&st, Page::Mining);
        st.shows_pool = false;
        let unasked = drawn(&st, Page::Mining);

        assert!(silent.contains("the pool has  —  (the pool has not answered)"), "{silent}");
        assert!(asked.contains("4 waiting, the oldest for 1m35s · 2 being proved  (as last read)") && asked.contains("1109 proved by 407 provers"), "{asked}");
        assert!(unasked.contains("not asked: pool_api is not set") && !unasked.contains("407 provers"), "{unasked}");
    }
}
