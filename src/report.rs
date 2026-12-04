//! The balance report: what each account of a provider holds, how much it should, and what to move where. A monitor
//! works out its own section; here is what a section is, and how one is written as markdown and as CSV. No I/O but
//! `save`, which writes the two files where the operator asked for them.
//!
//! Every word in a report is this program's own and every address is clipped: no name, log line or other text from
//! outside is put in one.

use crate::fmt::{short, utc};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    io::Write as _,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

/// How much stock to keep, counted in swaps of the largest size the provider offers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReportConfig {
    /// Under this many, stock is too low: the provider could not fill its own largest swap that many times.
    pub min_swaps: u32,
    /// Over this many, the rest is spare. Stock is filled up to here from what has come in.
    pub max_swaps: u32,
}

impl Default for ReportConfig {
    fn default() -> Self {
        Self { min_swaps: 1, max_swaps: 4 }
    }
}

impl ReportConfig {
    /// The range to keep where the largest swap is `swap`. A max set under the min is the min.
    pub fn range(&self, swap: u128) -> (u128, u128) {
        (swap.saturating_mul(self.min_swaps.into()), swap.saturating_mul(self.max_swaps.max(self.min_swaps).into()))
    }
}

/// What an amount counts. TAC and ETH are in units of 1e-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Tac,
    Eth,
    Sats,
}

impl Unit {
    fn name(self) -> &'static str {
        match self {
            Unit::Tac => "TAC",
            Unit::Eth => "ETH",
            Unit::Sats => "sats",
        }
    }
    /// For a program: no grouping and no unit. Cut, never rounded up.
    fn plain(self, v: u128) -> String {
        const ONE: u128 = 100_000_000;
        match self {
            Unit::Tac => format!("{}.{:02}", v / ONE, v % ONE / 1_000_000),
            Unit::Eth => format!("{}.{:04}", v / ONE, v % ONE / 10_000),
            Unit::Sats => v.to_string(),
        }
    }
    /// For a person: "1,993.75 TAC".
    pub fn show(self, v: u128) -> String {
        format!("{} {}", self.grouped(v), self.name())
    }
    fn grouped(self, v: u128) -> String {
        if v == 0 {
            return "0".into();
        }
        let plain = self.plain(v);
        let (whole, frac) = plain.split_once('.').map_or((plain.as_str(), None), |(w, f)| (w, Some(f)));
        let mut out = String::new();
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        frac.map_or(out.clone(), |f| format!("{out}.{f}"))
    }
}

/// What an account holds. `at_least` where the source only bounds it from below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub amount: u128,
    pub at_least: bool,
}

impl Held {
    pub fn exactly(amount: u128) -> Self {
        Self { amount, at_least: false }
    }
}

/// One kind of money in one account.
#[derive(Debug, Clone)]
pub struct Bucket {
    /// The account's friendly name, the same wherever the report speaks of it.
    pub account: &'static str,
    /// Whole; the report clips it. Empty while not known.
    pub address: String,
    pub unit: Unit,
    /// What the money there is for, in a sentence.
    pub role: &'static str,
    /// `None`: not read, and `missing` says what would read it.
    pub now: Option<Held>,
    pub missing: &'static str,
    /// The least and the most to keep. `None` while what it is worked out from is not read.
    pub keep: Option<(u128, u128)>,
    /// Said when `keep` is `None` beside a balance that was read: whose answer the range waits for.
    pub no_range: &'static str,
    /// Said when nothing is to be moved. Empty: "Leave it."
    pub idle: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Low,
    High,
    NotRead,
    /// The balance was read; what it should be was not.
    NoRange,
}

impl Bucket {
    pub fn status(&self) -> Status {
        match (self.now, self.keep) {
            (Some(h), Some((min, _))) if h.amount < min => Status::Low,
            (Some(h), Some((_, max))) if h.amount > max => Status::High,
            (Some(_), Some(_)) => Status::Ok,
            (Some(_), None) => Status::NoRange,
            (None, _) => Status::NotRead,
        }
    }
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::Low => "TOO LOW",
            Status::High => "TOO HIGH",
            Status::NotRead => "NOT READ",
            Status::NoRange => "NO RANGE",
        }
    }
}

/// One end of a move: a bucket, by its place in the section, or the operator's own money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Bucket(usize),
    Operator,
}

#[derive(Debug, Clone)]
pub struct Move {
    pub from: End,
    pub to: End,
    pub amount: u128,
    pub unit: Unit,
    /// What arrives, where it arrives as something else.
    pub becomes: Option<(u128, Unit)>,
    pub how: String,
}

/// One provider.
#[derive(Debug, Clone)]
pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    /// How money goes round in this provider.
    pub flow: &'static str,
    pub buckets: Vec<Bucket>,
    /// In the order they were worked out. The report lists those into an account that is too low first.
    pub moves: Vec<Move>,
    /// Swaps under way. `None`: the records could not be read.
    pub open: Option<usize>,
    /// The provider answers and its last tick went well.
    pub healthy: bool,
    /// What could not be read though it is set up, and what that leaves in doubt.
    pub warnings: Vec<&'static str>,
    /// The sources that are set up and have not answered yet: worth waiting for.
    pub waiting: Vec<&'static str>,
}

/// "bc1q8w…800h". Anything that does not read as an address is not repeated.
fn clip(address: &str) -> String {
    match address {
        "" => "address not known".into(),
        a if a.chars().all(|c| c.is_ascii_alphanumeric()) => short(a, 6, 4),
        _ => "address not readable".into(),
    }
}

/// The names of the sources that have not answered, of each with whether it has.
pub fn unanswered(sources: &[(bool, &'static str)]) -> Vec<&'static str> {
    sources.iter().filter(|(answered, _)| !answered).map(|(_, name)| *name).collect()
}

/// What the report is held up by, for the operator to see while it is. `left` is how much longer at most, in seconds.
pub fn held_up(sections: &[Section], left: u64) -> String {
    let who: Vec<String> = sections.iter().filter(|s| !s.waiting.is_empty()).map(|s| format!("{}: {}", s.id, s.waiting.join(", "))).collect();
    format!("tacmon: waiting for {}. After {left} s more the report is made without.", who.join("; "))
}

impl Section {
    fn name(&self, end: End) -> String {
        match end {
            End::Bucket(i) => self.buckets.get(i).map_or_else(String::new, |b| format!("{} ({})", b.account, clip(&b.address))),
            End::Operator => "your own wallet".into(),
        }
    }
    /// Money that is spare can wait; everything else is something the provider runs better for.
    fn pressing(m: &Move) -> bool {
        m.to != End::Operator
    }
    fn fills_low(&self, m: &Move) -> bool {
        matches!(m.to, End::Bucket(i) if self.buckets.get(i).is_some_and(|b| b.status() == Status::Low))
    }
    fn instruction(&self, m: &Move) -> String {
        let amount = m.unit.show(m.amount);
        let becomes = m.becomes.map_or_else(String::new, |(v, u)| format!(", as about {}", u.show(v)));
        match (m.from, m.to) {
            (End::Operator, to) => format!("Add {amount} to {}", self.name(to)),
            (from, End::Operator) => format!("Take out up to {amount} from {}", self.name(from)),
            (from, to) => format!("Move {amount} from {} to {}{becomes}", self.name(from), self.name(to)),
        }
    }
    /// What to do about one bucket, whole: what stays, what goes and where, what comes.
    fn action(&self, i: usize) -> String {
        let b = &self.buckets[i];
        let now = match (b.now, b.keep) {
            (Some(now), Some(_)) => now,
            (Some(_), None) => return format!("Cannot say. {}", b.no_range),
            (None, _) => return format!("Cannot say. {}", b.missing),
        };
        let out: Vec<&Move> = self.moves.iter().filter(|m| m.from == End::Bucket(i)).collect();
        let gone = out.iter().fold(0u128, |t, m| t.saturating_add(m.amount));
        let mut said = Vec::new();
        if !out.is_empty() {
            said.push(format!("Keep {}.", b.unit.show(now.amount.saturating_sub(gone))));
        }
        for m in out {
            said.push(match m.to {
                End::Operator => format!("{} is spare: take it out, or leave it.", m.unit.show(m.amount)),
                to => format!("Move {} to {}.", m.unit.show(m.amount), self.name(to)),
            });
        }
        for m in self.moves.iter().filter(|m| m.to == End::Bucket(i)) {
            let (v, u) = m.becomes.unwrap_or((m.amount, m.unit));
            said.push(format!("Add {} from {}.", u.show(v), self.name(m.from)));
        }
        if said.is_empty() {
            said.push(if b.idle.is_empty() { "Leave it.".into() } else { b.idle.into() });
        }
        said.join(" ")
    }
    fn caution(&self) -> Option<String> {
        match self.open {
            _ if !self.healthy => {
                Some("The provider does not answer, or its last tick failed. Fix that before moving anything; figures here may be missing.".into())
            }
            None => Some("Its swap records could not be read, so swaps may be under way. Check before moving anything.".into()),
            Some(0) => None,
            Some(n) => Some(format!("{n} swap{} under way. Wait until none is before moving anything out.", if n == 1 { " is" } else { "s are" })),
        }
    }
}

/// The report as markdown.
pub fn markdown(sections: &[Section], cfg: &ReportConfig, now: u64, demo: bool) -> String {
    let mut o = format!("# Balance report{}\n\n{}\n\n## Do this now\n\n", if demo { " (made-up data)" } else { "" }, utc(now));
    let all = || {
        sections.iter().flat_map(|s| {
            let mut moves: Vec<&Move> = s.moves.iter().collect();
            // a stable sort: two moves into one account keep their order, which what they say relies on
            moves.sort_by_key(|m| !s.fills_low(m));
            moves.into_iter().map(move |m| (s, m))
        })
    };
    let list = |o: &mut String, pressing: bool| {
        let mut n = 0;
        for (s, m) in all().filter(|(_, m)| Section::pressing(m) == pressing) {
            n += 1;
            let _ = writeln!(o, "{n}. **{}: {}.** {}", s.title, s.instruction(m), m.how);
        }
        n
    };
    for s in sections {
        for c in s.caution().iter().map(String::as_str).chain(s.warnings.iter().copied()) {
            let _ = write!(o, "> **{}: {c}**\n\n", s.title);
        }
    }
    let unread = sections.iter().flat_map(|s| &s.buckets).any(|b| matches!(b.status(), Status::NotRead | Status::NoRange));
    if list(&mut o, true) == 0 {
        o.push_str(if unread {
            "Nothing, by what could be read. Some figures could not be: see NOT READ and NO RANGE below.\n"
        } else {
            "Nothing. Every account holds what it should.\n"
        });
    }
    if all().any(|(_, m)| !Section::pressing(m)) {
        o.push_str("\n## Spare money\n\nMore than the provider needs. Take it out, or leave it for later.\n\n");
        list(&mut o, false);
    }
    for s in sections {
        let _ = write!(o, "\n## {} (`{}`)\n\n{}\n\n| Account | Holds now | Keep | Status | What to do |\n|---|---|---|---|---|\n", s.title, s.id, s.flow);
        for (i, b) in s.buckets.iter().enumerate() {
            let held = b.now.map_or("not read".into(), |h| format!("{}{}", if h.at_least { "at least " } else { "" }, b.unit.show(h.amount)));
            let keep = match b.keep {
                None => "not known".into(),
                Some((min, max)) => format!("{} to {}", b.unit.grouped(min), b.unit.show(max)),
            };
            let _ = writeln!(o, "| **{}, {}** `{}` | {held} | {keep} | {} | {} |", b.account, b.unit.name(), clip(&b.address), b.status().label(), s.action(i));
        }
        o.push_str("\nWhat each is for:\n\n");
        for b in &s.buckets {
            let _ = writeln!(o, "- **{}, {}**: {}", b.account, b.unit.name(), b.role);
        }
    }
    let _ = write!(
        o,
        "\n## How to read this\n\n\
         - **Keep** is the least and the most to hold. Stock is counted in swaps of the largest size the provider offers: {} at least, {} at most. Change it under `[report]` in tacmon's configuration.\n\
         - Addresses are shortened. Copy a whole one from tacmon's Overview page, never from here.\n\
         - Before moving coins out of a provider's Bitcoin address by hand, see that no swap is under way and stop that provider, so you do not both spend the same coin. Start it again after.\n\
         - Amounts leave out network, bridge and exchange fees.\n",
        cfg.min_swaps,
        cfg.max_swaps.max(cfg.min_swaps)
    );
    o
}

/// The same as CSV: a row for each account and asset. Amounts are bare numbers in the row's asset.
pub fn csv(sections: &[Section], now: u64) -> String {
    let mut o = String::from("generated_at,provider,account,address,asset,status,holds_now,holds_at_least,keep_min,keep_max,move_out,spare,add,what_to_do\n");
    for s in sections {
        for (i, b) in s.buckets.iter().enumerate() {
            let sum = |it: &mut dyn Iterator<Item = u128>| b.unit.plain(it.fold(0, u128::saturating_add));
            let here = End::Bucket(i);
            let opt = |v: Option<u128>| v.map_or_else(String::new, |v| b.unit.plain(v));
            let mut what = s.action(i);
            if let Some(c) = s.caution().filter(|_| s.moves.iter().any(|m| m.from == here)) {
                what = format!("{c} Then: {what}");
            }
            let row = [
                utc(now),
                s.id.into(),
                b.account.into(),
                clip(&b.address),
                b.unit.name().into(),
                b.status().label().into(),
                opt(b.now.map(|h| h.amount)),
                b.now.map_or("", |h| if h.at_least { "yes" } else { "no" }).into(),
                opt(b.keep.map(|k| k.0)),
                opt(b.keep.map(|k| k.1)),
                sum(&mut s.moves.iter().filter(|m| m.from == here && m.to != End::Operator).map(|m| m.amount)),
                sum(&mut s.moves.iter().filter(|m| m.from == here && m.to == End::Operator).map(|m| m.amount)),
                sum(&mut s.moves.iter().filter(|m| m.to == here).map(|m| m.becomes.map_or(m.amount, |(v, _)| v))),
                what,
            ];
            o.push_str(&row.map(|f| if f.contains([',', '"', '\n']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f }).join(","));
            o.push('\n');
        }
    }
    o
}

/// Writes both into `dir`, named by the time, readable by this user only, as is a directory made for them. A file that is there is never written over.
pub fn save(dir: &Path, now: u64, markdown: &str, csv: &str) -> Result<[PathBuf; 2]> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).with_context(|| format!("making {}", dir.display()))?;
    let stamp: String = utc(now).chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let put = |ext: &str, text: &str| -> Result<PathBuf> {
        let path = dir.join(format!("balance-report-{stamp}.{ext}"));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).with_context(|| format!("writing {}", path.display()))?;
        f.write_all(text.as_bytes()).with_context(|| format!("writing {}", path.display()))?;
        Ok(path)
    };
    Ok([put("md", markdown)?, put("csv", csv)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(account: &'static str, address: &str, now: Option<u128>, keep: (u128, u128)) -> Bucket {
        Bucket {
            account,
            address: address.into(),
            unit: Unit::Sats,
            role: "a role",
            now: now.map(Held::exactly),
            missing: "Set the explorer.",
            keep: Some(keep),
            no_range: "See that it answers.",
            idle: "",
        }
    }
    fn section() -> Section {
        let m = |to, amount| Move { from: End::Bucket(0), to, amount, unit: Unit::Sats, becomes: None, how: "Like so.".into() };
        Section {
            id: "x",
            title: "X",
            flow: "Round.",
            buckets: vec![
                bucket("Till", "bc1qaaaaaaaaaaaaaaaaaaaazzzz", Some(5_000), (0, 100)),
                bucket("Shelf", "bc1qbbbbbbbbbbbbbbbbbbbbyyyy", Some(10), (1_000, 4_000)),
                bucket("Drawer", "", None, (1, 2)),
            ],
            moves: vec![m(End::Bucket(1), 3_990), m(End::Operator, 1_010)],
            open: Some(0),
            healthy: true,
            warnings: vec![],
            waiting: vec![],
        }
    }

    #[test]
    fn a_row_says_what_stays_what_goes_and_where_with_the_address_clipped() {
        let s = section();

        let out = markdown(&[s], &ReportConfig::default(), 0, false);

        assert!(out.contains("1. **X: Move 3,990 sats from Till (bc1qaa…zzzz) to Shelf (bc1qbb…yyyy).** Like so."), "{out}");
        assert!(out.contains("| TOO HIGH | Keep 0 sats. Move 3,990 sats to Shelf (bc1qbb…yyyy). 1,010 sats is spare: take it out, or leave it. |"), "{out}");
        assert!(out.contains("| TOO LOW | Add 3,990 sats from Till (bc1qaa…zzzz). |"), "{out}");
        assert!(!out.contains("bc1qaaaaaaaaaaaaaaaaaaaazzzz"), "{out}");
    }

    #[test]
    fn what_was_not_read_is_never_a_zero_and_never_all_well() {
        let s = Section { moves: vec![], buckets: vec![bucket("Drawer", "", None, (1, 2))], ..section() };

        let (md, table) = (markdown(std::slice::from_ref(&s), &ReportConfig::default(), 0, false), csv(&[s], 0));

        assert!(md.contains("Nothing, by what could be read.") && md.contains("| not read | 1 to 2 sats | NOT READ | Cannot say. Set the explorer. |"), "{md}");
        assert!(table.contains(",NOT READ,,,1,2,"), "{table}");
    }

    #[test]
    fn a_balance_that_was_read_without_its_range_is_not_called_unread_and_names_what_the_range_waits_for() {
        let s = Section { moves: vec![], buckets: vec![Bucket { keep: None, ..bucket("Till", "", Some(5), (0, 0)) }], ..section() };

        let (md, table) = (markdown(std::slice::from_ref(&s), &ReportConfig::default(), 0, false), csv(&[s], 0));

        assert!(md.contains("Nothing, by what could be read.") && md.contains("| 5 sats | not known | NO RANGE | Cannot say. See that it answers. |"), "{md}");
        assert!(table.contains(",NO RANGE,5,no,,,"), "{table}");
    }

    #[test]
    fn moves_into_an_account_that_is_too_low_are_listed_first_and_otherwise_keep_their_order() {
        let m = |to, amount| Move { from: End::Operator, to: End::Bucket(to), amount, unit: Unit::Sats, becomes: None, how: String::new() };
        let s = Section { moves: vec![m(0, 1), m(1, 2), m(0, 3), m(1, 4)], ..section() };

        let out = markdown(&[s], &ReportConfig::default(), 0, false);

        let listed: Vec<&str> = out.lines().filter_map(|l| l.split_once("**X: Add ")?.1.split(' ').next()).collect();
        assert_eq!(listed, ["2", "4", "1", "3"]);
    }

    #[test]
    fn what_holds_the_report_up_is_named_by_provider() {
        let held = Section { waiting: unanswered(&[(true, "a"), (false, "b"), (false, "c")]), ..section() };

        let out = held_up(&[section(), held], 195);

        assert_eq!(out, "tacmon: waiting for x: b, c. After 195 s more the report is made without.");
    }

    #[test]
    fn swaps_under_way_are_said_before_anything_is_moved() {
        let s = Section { open: Some(2), ..section() };

        let (md, table) = (markdown(std::slice::from_ref(&s), &ReportConfig::default(), 0, false), csv(&[s], 0));

        assert!(md.contains("> **X: 2 swaps are under way. Wait until none is before moving anything out.**"), "{md}");
        assert!(table.contains("Wait until none is before moving anything out. Then: Keep 0 sats."), "{table}");
    }

    #[test]
    fn every_csv_row_has_a_field_for_each_heading_and_bare_numbers() {
        let s = section();

        let out = csv(&[s], 0);

        let till = out.lines().nth(1).expect("a row");
        assert!(till.starts_with("1970-01-01T00:00:00Z,x,Till,bc1qaa…zzzz,sats,TOO HIGH,5000,no,0,100,3990,1010,0,\"Keep 0 sats."), "{till}");
        assert_eq!(out.lines().count(), 4);
    }

    #[test]
    fn an_address_that_could_break_the_table_is_not_repeated() {
        let odd = ["", "bc1q|x", "a\nb", "bc1qaaaaaaaaaaaaaaaazzzz"];

        let out = odd.map(clip);

        assert_eq!(out, ["address not known", "address not readable", "address not readable", "bc1qaa…zzzz"]);
    }

    #[test]
    fn amounts_are_cut_and_a_max_under_the_min_is_the_min() {
        let cfg = ReportConfig { min_swaps: 3, max_swaps: 1 };

        let out = (Unit::Tac.show(199_375_999_999), Unit::Eth.plain(1_999_999), Unit::Sats.show(1_234_567), cfg.range(10), cfg.range(u128::MAX));

        assert_eq!(out, ("1,993.75 TAC".into(), "0.0199".into(), "1,234,567 sats".into(), (30, 30), (u128::MAX, u128::MAX)));
    }

    #[test]
    fn saving_writes_both_files_for_this_user_only_and_never_over_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("tacmon-report-{}", std::process::id()));

        let first = save(&dir, 1_796_380_800, "# md", "a,b");
        let second = save(&dir, 1_796_380_800, "other", "other");

        let [md, table] = first.expect("written");
        let read = (std::fs::read_to_string(&md).expect("md"), std::fs::read_to_string(&table).expect("csv"));
        let mode = |p: &Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
        let modes = (mode(&dir), mode(&md), mode(&table));
        std::fs::remove_dir_all(&dir).expect("removed");
        assert_eq!((read, modes, second.is_err()), (("# md".into(), "a,b".into()), (0o700, 0o600, 0o600), true));
    }
}
