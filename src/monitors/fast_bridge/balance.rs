//! What each of the provider's accounts should hold, and what to move where, for the balance report. Arithmetic only:
//! no state, no I/O.

use super::{
    model::{ReverseSide, Terms},
    upkeep::{LOW_SWAPS, SATS_PER_SWAP},
};
use crate::report::{Bucket, End, Held, Move, ReportConfig, Section, Unit};

/// ETH at the pool account for gas, in 1e-8 ETH: Tacit's guide is about 0.01, and five times that is plenty.
const GAS: (u128, u128) = (1_000_000, 5_000_000);
/// Sats for Bitcoin fees at either address: from where the Maintenance page calls it low, to twenty swaps' worth.
const FEES: (u128, u128) = ((SATS_PER_SWAP * LOW_SWAPS) as u128, (SATS_PER_SWAP * 20) as u128);

pub struct Facts<'a> {
    pub cfg: &'a ReportConfig,
    pub terms: Option<&'a Terms>,
    /// Private TAC not promised, by the provider's log.
    pub log_free: Option<u128>,
    pub reverse: Option<&'a ReverseSide>,
    /// The TAC of finished swaps still at the main address: what can be told without the key, so a lower bound.
    pub main_tac: Option<u128>,
    /// Plain sats at each address.
    pub main_sats: Option<u128>,
    pub reverse_sats: Option<u128>,
    /// The TAC at the reverse address, as a tool with the key read it.
    pub reverse_tac: Option<u128>,
    pub gas: Option<u128>,
    pub main_address: &'a str,
    pub reverse_address: &'a str,
    pub pool_account: &'a str,
    pub open: Option<usize>,
    pub healthy: bool,
    /// `status_cmd` is set and gave no answer.
    pub no_status: bool,
    pub waiting: Vec<&'static str>,
}

const MAIN_TAC: usize = 0;
const POOL: usize = 1;
const REVERSE_TAC: usize = 2;
const MAIN_SATS: usize = 3;
const REVERSE_SATS: usize = 4;
const ETH: usize = 5;

/// What a side has to sell. It says no more than its largest swap, so an answer that full is only a lower bound; one
/// under that is the whole of it, and newer than the log.
fn stock(terms: &Terms, log: Option<u128>) -> Option<Held> {
    match (terms.available, log) {
        (Some(a), Some(l)) if a >= terms.max => Some(Held { amount: a.max(l), at_least: l < a }),
        (Some(a), None) if a >= terms.max => Some(Held { amount: a, at_least: true }),
        // it says 0 for anything under its smallest swap, where the log has the figure
        (Some(0), Some(l)) if l < terms.min => Some(Held::exactly(l)),
        (Some(a), _) => Some(Held::exactly(a)),
        (None, l) => l.map(Held::exactly),
    }
}

pub fn section(f: Facts) -> Section {
    const EXPLORER: &str = "Set fast_bridge.btc_explorer, and see that the explorer answers.";
    // every range that can be unknown comes from the terms of one side or the other
    const NO_TERMS: &str = "The provider has not said its terms, which the range comes from. See that it answers.";
    let on = match f.reverse {
        Some(ReverseSide::On { terms, .. }) => Some(terms),
        _ => None,
    };
    let off = f.reverse == Some(&ReverseSide::Off);
    let bucket = |account, address: &str, unit, role, now, missing, keep| Bucket {
        account,
        address: address.into(),
        unit,
        role,
        now,
        missing,
        keep,
        no_range: NO_TERMS,
        idle: "",
    };
    let reverse_keep = |range| if off { Some((0, 0)) } else { on.map(|_| range) };
    let buckets = vec![
        bucket(
            "Main Bitcoin",
            f.main_address,
            Unit::Tac,
            "what users paid you. It earns nothing here: it belongs back in stock.",
            f.main_tac.map(|amount| Held { amount, at_least: true }),
            EXPLORER,
            // less than the smallest swap is not worth a move
            f.terms.map(|t| (0, t.min)),
        ),
        bucket(
            "Private pool",
            f.pool_account,
            Unit::Tac,
            "stock. Users bridging from Bitcoin are paid from it; when it is empty the provider turns them away.",
            f.terms.and_then(|t| stock(t, f.log_free)),
            "The provider does not answer.",
            f.terms.map(|t| f.cfg.range(t.max)),
        ),
        bucket(
            "Reverse Bitcoin",
            f.reverse_address,
            Unit::Tac,
            "stock for the other direction. Users bridging to Bitcoin are paid from it, and what they pay lands in the private pool.",
            f.reverse_tac.map(Held::exactly).or_else(|| on.and_then(|t| stock(t, None))),
            "Set fast_bridge.status_cmd, and see that the provider answers.",
            reverse_keep(on.map_or((0, 0), |t| f.cfg.range(t.max))),
        ),
        bucket("Main Bitcoin", f.main_address, Unit::Sats, "Bitcoin fees for taking what users paid.", f.main_sats.map(Held::exactly), EXPLORER, Some(FEES)),
        bucket(
            "Reverse Bitcoin",
            f.reverse_address,
            Unit::Sats,
            "Bitcoin fees for the other direction.",
            f.reverse_sats.map(Held::exactly),
            EXPLORER,
            reverse_keep(FEES),
        ),
        bucket(
            "Ethereum account",
            f.pool_account,
            Unit::Eth,
            "gas. TAC (the ERC-20) sent to this address is also how new stock gets in.",
            f.gas.map(Held::exactly),
            "Set fast_bridge.eth_rpc, and see that it answers.",
            Some(GAS),
        ),
    ];

    let mut moves = Vec::new();
    let mut go = |from, to, amount: u128, unit, how: &str| {
        if amount > 0 {
            moves.push(Move { from, to, amount, unit, becomes: None, how: how.into() });
        }
    };
    let room = |i: usize| buckets[i].now.zip(buckets[i].keep).map_or(0, |(h, (_, max))| max.saturating_sub(h.amount));
    let short = |i: usize| buckets[i].now.zip(buckets[i].keep).map_or(0, |(h, (min, _))| min.saturating_sub(h.amount));
    let over = |i: usize| buckets[i].now.zip(buckets[i].keep).map_or(0, |(h, (_, max))| h.amount.saturating_sub(max));

    // what came in fills the pool, then the other direction, and the rest is spare
    let came = if over(MAIN_TAC) > 0 { buckets[MAIN_TAC].now.map_or(0, |h| h.amount) } else { 0 };
    let to_pool = came.min(room(POOL));
    let to_reverse = (came - to_pool).min(room(REVERSE_TAC));
    // a spare figure is only one where both places it could go have been read
    let known = [POOL, REVERSE_TAC].iter().all(|i| buckets[*i].now.is_some() && buckets[*i].keep.is_some());
    let spare = if known { came - to_pool - to_reverse } else { 0 };
    go(
        End::Bucket(MAIN_TAC),
        End::Bucket(POOL),
        to_pool,
        Unit::Tac,
        "In the Tacit app, sign in with this provider's main key and use the Bridge tab. The bridge cannot carry every note: move what it offers.",
    );
    go(
        End::Bucket(MAIN_TAC),
        End::Bucket(REVERSE_TAC),
        to_reverse,
        Unit::Tac,
        "In the Tacit app, signed in with the main key, send it to the reverse key's own Tacit address (`scripts/helpers/fast-bridge status` prints it).",
    );
    go(
        End::Operator,
        End::Bucket(POOL),
        short(POOL).saturating_sub(to_pool),
        Unit::Tac,
        if f.main_tac.is_some() {
            "Main Bitcoin may hold more than could be counted: bridge all the Tacit app shows there first, then run this report again. If it is still low, send TAC (the ERC-20, on Ethereum) to the Ethereum account, the same address. The provider puts it into the pool by itself where its refill is on."
        } else {
            "What users paid you could not be read: use that first. Otherwise send TAC (the ERC-20, on Ethereum) to the Ethereum account, the same address."
        },
    );
    go(
        End::Operator,
        End::Bucket(REVERSE_TAC),
        short(REVERSE_TAC).saturating_sub(to_reverse),
        Unit::Tac,
        "Send TAC on Bitcoin to the reverse key's own Tacit address.",
    );

    let lend = short(REVERSE_SATS).min(buckets[MAIN_SATS].now.map_or(0, |h| h.amount.saturating_sub(FEES.0)));
    let lend = if lend == short(REVERSE_SATS) { lend } else { 0 };
    go(
        End::Bucket(MAIN_SATS),
        End::Bucket(REVERSE_SATS),
        lend,
        Unit::Sats,
        "tacmon's Maint page prints the command. It moves a whole coin, so a little more may go.",
    );
    const PLAIN: &str = "Send plain sats from any Bitcoin wallet.";
    // `lend` is all of what is short or nothing, by the line that settles it above: this cannot go under zero
    go(End::Operator, End::Bucket(REVERSE_SATS), short(REVERSE_SATS) - lend, Unit::Sats, PLAIN);
    go(End::Operator, End::Bucket(MAIN_SATS), short(MAIN_SATS), Unit::Sats, PLAIN);
    go(End::Operator, End::Bucket(ETH), short(ETH), Unit::Eth, "Send ETH on Ethereum mainnet.");

    go(End::Bucket(MAIN_TAC), End::Operator, spare, Unit::Tac, "Both stocks are full. Use the Tacit app: an ordinary Bitcoin wallet can destroy TAC.");
    for i in [POOL, REVERSE_TAC, MAIN_SATS, REVERSE_SATS] {
        let how = if i == MAIN_SATS || i == REVERSE_SATS {
            "Use the Tacit app, never an ordinary Bitcoin wallet: it can destroy the TAC at this address."
        } else {
            "In the Tacit app, signed in with the key of this account."
        };
        go(End::Bucket(i), End::Operator, over(i), buckets[i].unit, how);
    }
    go(End::Bucket(ETH), End::Operator, over(ETH), Unit::Eth, "More than gas needs.");

    Section {
        id: "fast-bridge",
        title: "TAC bridge",
        flow: "Users pay TAC into **Main Bitcoin** and are paid from the **Private pool**. Going the other way they pay into the **Private pool** and are paid from **Reverse Bitcoin**.",
        buckets,
        moves,
        open: f.open,
        healthy: f.healthy,
        warnings: if f.no_status {
            vec![
                "`status_cmd` gave no answer, so the TAC at Reverse Bitcoin is only what the provider says it can sell. Run `scripts/helpers/fast-bridge status` to see why.",
            ]
        } else {
            vec![]
        },
        waiting: f.waiting,
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::UNIT;
    use super::*;
    use crate::report::Status;

    fn t(v: u128) -> u128 {
        v * UNIT
    }
    fn terms(available: u128) -> Terms {
        Terms { min: t(15), max: t(500), available: Some(available), ..Default::default() }
    }
    fn on(available: u128) -> ReverseSide {
        ReverseSide::On { terms: terms(available), open: Some(0), max_open: 2 }
    }
    fn facts<'a>(cfg: &'a ReportConfig, terms: &'a Terms, reverse: &'a ReverseSide) -> Facts<'a> {
        Facts {
            cfg,
            terms: Some(terms),
            log_free: None,
            reverse: Some(reverse),
            main_tac: Some(0),
            main_sats: Some(48_000),
            reverse_sats: Some(31_000),
            reverse_tac: Some(t(600)),
            gas: Some(1_743_000),
            main_address: "bc1qmain",
            reverse_address: "bc1qreverse",
            pool_account: "0xpool",
            open: Some(0),
            healthy: true,
            no_status: false,
            waiting: vec![],
        }
    }
    fn went(s: &Section) -> Vec<(End, End, u128)> {
        s.moves.iter().map(|m| (m.from, m.to, m.amount)).collect()
    }

    #[test]
    fn what_came_in_fills_the_pool_then_the_other_direction_and_the_rest_is_spare() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(0), on(t(500)));
        let f = Facts { main_tac: Some(t(4_000)), log_free: Some(t(6)), ..facts(&cfg, &own, &rev) };

        let s = section(f);

        let main = End::Bucket(MAIN_TAC);
        assert_eq!(went(&s), [(main, End::Bucket(POOL), t(1_994)), (main, End::Bucket(REVERSE_TAC), t(1_400)), (main, End::Operator, t(606))]);
    }

    #[test]
    fn an_empty_pool_with_nothing_come_in_asks_for_the_least_from_outside() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(0), on(t(500)));

        let s = section(facts(&cfg, &own, &rev));

        assert_eq!(went(&s), [(End::Operator, End::Bucket(POOL), t(500))]);
        assert_eq!(s.buckets[POOL].status(), Status::Low);
    }

    #[test]
    fn a_provider_in_range_has_nothing_to_do() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(t(500)), on(t(500)));

        let s = section(facts(&cfg, &own, &rev));

        assert!(s.moves.is_empty() && s.buckets.iter().all(|b| b.status() == Status::Ok), "{s:?}");
    }

    #[test]
    fn an_answer_at_the_largest_swap_is_a_lower_bound_and_one_under_it_beats_an_old_log() {
        let cases = [(t(500), None), (t(500), Some(t(1_800))), (t(300), Some(t(1_800))), (0, Some(t(6)))];

        let out = cases.map(|(a, log)| stock(&terms(a), log));

        let want = [Held { amount: t(500), at_least: true }, Held::exactly(t(1_800)), Held::exactly(t(300)), Held::exactly(t(6))];
        assert_eq!(out, want.map(Some));
    }

    #[test]
    fn nothing_is_moved_or_called_spare_on_figures_that_were_not_read() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(t(500)), on(t(500)));
        let f = Facts {
            terms: None,
            reverse: None,
            main_tac: Some(t(4_000)),
            reverse_tac: None,
            main_sats: None,
            reverse_sats: None,
            gas: None,
            ..facts(&cfg, &own, &rev)
        };

        let s = section(f);

        let status: Vec<Status> = s.buckets.iter().map(Bucket::status).collect();
        assert!(s.moves.is_empty(), "{s:?}");
        assert_eq!((status[MAIN_TAC], &status[POOL..]), (Status::NoRange, &[Status::NotRead; 5][..]));
    }

    #[test]
    fn fees_for_the_reverse_side_come_from_the_main_address_only_where_it_can_spare_them() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(t(500)), on(t(500)));
        let rich = Facts { reverse_sats: Some(4_600), ..facts(&cfg, &own, &rev) };
        let poor = Facts { main_sats: Some(15_000), ..Facts { reverse_sats: Some(4_600), ..facts(&cfg, &own, &rev) } };

        let out = [went(&section(rich)), went(&section(poor))];

        let to = End::Bucket(REVERSE_SATS);
        assert_eq!(out, [[(End::Bucket(MAIN_SATS), to, 10_000)], [(End::Operator, to, 10_000)]]);
    }
}
