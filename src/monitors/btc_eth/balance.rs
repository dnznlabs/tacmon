//! What each of the provider's accounts should hold, and what to move where, for the balance report. Arithmetic only:
//! no state, no I/O. Sats and pool ETH are never added to one another: one becomes the other at the provider's price.

use super::model::{ReverseSide, Terms};
use crate::report::{Bucket, End, Held, Move, ReportConfig, Section, Unit};

/// The sats under which a provider says it is low, across its addresses (Tacit's `FB_LP_ALERT_LOW_SATS`).
const LOW_SATS: u128 = 100_000;
/// The least the provider moves from its main address to its reverse one by itself (Tacit's `minBatchSats`).
const RECYCLE_SATS: u128 = 150_000;

pub struct Facts<'a> {
    pub cfg: &'a ReportConfig,
    /// The operator says the Tacit site offers this provider's ETH→BTC side.
    pub listed: bool,
    pub terms: Option<&'a Terms>,
    pub reverse: Option<&'a ReverseSide>,
    /// ETH per BTC, by the provider.
    pub price: Option<f64>,
    /// Private ETH not promised, in pool units.
    pub pool_eth: Option<u128>,
    pub main_sats: Option<u128>,
    pub reverse_sats: Option<u128>,
    /// The pool account's own ETH, what is kept of it for gas, and the least over that the provider shields, in 1e-8 ETH.
    pub gas: Option<u128>,
    pub gas_reserve: u128,
    pub min_chunk: u128,
    pub auto_shield: bool,
    pub main_address: &'a str,
    pub reverse_address: &'a str,
    pub pool_account: &'a str,
    pub open: Option<usize>,
    pub healthy: bool,
    pub waiting: Vec<&'static str>,
}

const MAIN: usize = 0;
const POOL: usize = 1;
const REVERSE: usize = 2;
const ETH: usize = 3;

/// Sats and pool units are both 1e-8 of a coin, so the price carries one to the other. A float cast stops at the ends.
fn to_eth(sats: u128, price: f64) -> u128 {
    (sats as f64 * price) as u128
}
fn to_sats(eth: u128, price: f64) -> u128 {
    (eth as f64 / price) as u128
}

pub fn section(f: Facts) -> Section {
    const EXPLORER: &str = "Set btc_eth.btc_explorer, and see that the explorer answers.";
    let price = f.price.filter(|p| p.is_finite() && *p > 0.0);
    let on = match f.reverse {
        Some(ReverseSide::On { terms, .. }) => Some(terms),
        _ => None,
    };
    let off = f.reverse == Some(&ReverseSide::Off);
    // sats nothing sells: no amount is too little, and once they are worth a swap they go, down to what keeps the provider from calling itself low
    let unsold = (0, LOW_SATS + RECYCLE_SATS);
    // while the reverse side is on the provider empties its main address into the reverse one by itself
    let main_keep = if off { Some(unsold) } else { on.map(|_| (0, 2 * RECYCLE_SATS)) };
    let reverse_keep = match on {
        _ if off => Some(unsold),
        Some(t) if f.listed => price.map(|p| f.cfg.range(to_sats(t.max, p))),
        Some(_) => Some(unsold),
        None => None,
    };
    const NO_TERMS: &str = "The provider has not said its terms, which the range comes from. See that it answers.";
    const NO_PRICE: &str = "The provider has not said its price, which the range comes from. See that it has one, and that btc_eth.log_cmd reads its log.";
    let bucket = |account, address: &str, unit, role, now: Option<u128>, missing, keep, idle| Bucket {
        account,
        address: address.into(),
        unit,
        role,
        now: now.map(Held::exactly),
        missing,
        keep,
        no_range: NO_TERMS,
        idle,
    };
    let mut buckets = vec![
        bucket(
            "Main Bitcoin",
            f.main_address,
            Unit::Sats,
            "what users paid you.",
            f.main_sats,
            EXPLORER,
            main_keep,
            match (off, f.main_sats.is_some_and(|s| s > 2 * RECYCLE_SATS)) {
                (true, _) => "Leave it.",
                (false, true) => "The provider should have moved this to Reverse Bitcoin by itself. Look for `recycle` on the Log page.",
                (false, false) => "Leave it. The provider moves it to Reverse Bitcoin by itself, from 150,000 sats up.",
            },
        ),
        bucket(
            "Private pool",
            f.pool_account,
            Unit::Eth,
            "stock. Users swapping BTC for ETH are paid from it; when it is empty the provider turns them away.",
            f.pool_eth,
            "The provider has not said what it holds.",
            f.terms.zip(price).map(|(t, p)| f.cfg.range(to_eth(t.max, p))),
            "",
        ),
        bucket(
            "Reverse Bitcoin",
            f.reverse_address,
            Unit::Sats,
            if f.listed {
                "stock for the other direction. Users swapping ETH for BTC are paid from it."
            } else {
                "what users paid you, piling up. The Tacit site offers ETH for BTC only from providers it names, so nothing sells these sats. (Is yours named? Set `btc_eth.reverse_listed = true`.)"
            },
            f.reverse_sats,
            EXPLORER,
            reverse_keep,
            "",
        ),
        bucket(
            "Ethereum account",
            f.pool_account,
            Unit::Eth,
            "gas, and the way in for new stock: ETH over the gas reserve goes into the private pool.",
            f.gas,
            "Set btc_eth.eth_rpc, and see that it answers.",
            // the provider itself calls gas low at half its reserve
            Some((f.gas_reserve / 2, f.gas_reserve.saturating_add(f.min_chunk))),
            "",
        ),
    ];

    // these two ranges take the price as well as a side's terms
    for (i, has_terms) in [(POOL, f.terms.is_some()), (REVERSE, on.is_some())] {
        if has_terms {
            buckets[i].no_range = NO_PRICE;
        }
    }

    let mut moves = Vec::new();
    let mut go = |from, to, amount: u128, unit, becomes, how: String| {
        if amount > 0 {
            moves.push(Move { from, to, amount, unit, becomes, how });
        }
    };
    let gap = |i: usize| buckets[i].now.zip(buckets[i].keep);
    let room = gap(POOL).map_or(0, |(h, (_, max))| max.saturating_sub(h.amount));
    let short = |i: usize| gap(i).map_or(0, |(h, (min, _))| min.saturating_sub(h.amount));
    let shield =
        if f.auto_shield { "The provider puts it into the private pool by itself." } else { "Then shield it: tacmon's Maint page prints the command." };

    let from = if off { MAIN } else { REVERSE };
    let excess = gap(from).filter(|(h, (_, max))| h.amount > *max).map_or(0, |(h, (_, max))| h.amount - if f.listed && !off { max } else { LOW_SATS });
    let (refill, filled) = price.map_or((0, 0), |p| {
        let sats = excess.min(to_sats(room, p));
        (sats, to_eth(sats, p))
    });
    go(
        End::Bucket(from),
        End::Bucket(POOL),
        refill,
        Unit::Sats,
        Some((filled, Unit::Eth)),
        format!("Swap the sats to ETH wherever you like, then send the ETH on Ethereum mainnet to the Ethereum account, the same address. {shield}"),
    );
    go(
        End::Operator,
        End::Bucket(POOL),
        short(POOL).saturating_sub(filled),
        Unit::Eth,
        None,
        format!("Send ETH on Ethereum mainnet to the Ethereum account, the same address. {shield}"),
    );
    let gas_short = if short(ETH) > 0 { f.gas_reserve.saturating_sub(f.gas.unwrap_or(0)) } else { 0 };
    go(End::Operator, End::Bucket(ETH), gas_short, Unit::Eth, None, "Send ETH on Ethereum mainnet. It stays there as gas.".into());
    if f.listed {
        go(End::Operator, End::Bucket(REVERSE), short(REVERSE), Unit::Sats, None, "Send plain sats from any Bitcoin wallet.".into());
    }
    // what is over the gas reserve is stock that has not been put into the pool
    let unshielded = gap(ETH).map_or(0, |(h, (_, max))| if h.amount > max { h.amount - f.gas_reserve } else { 0 });
    if !f.auto_shield {
        go(End::Bucket(ETH), End::Bucket(POOL), unshielded, Unit::Eth, None, "Shield it: tacmon's Maint page prints the command.".into());
    }
    // with the pool not read there is no telling what it needs, so nothing is called spare
    if gap(POOL).is_some() {
        // `refill` is `excess` at most, or 0 without a price: this cannot go under zero
        go(End::Bucket(from), End::Operator, excess - refill, Unit::Sats, None, "The private pool needs no more than the moves above give it.".into());
        let over = gap(POOL).map_or(0, |(h, (_, max))| h.amount.saturating_sub(max));
        go(End::Bucket(POOL), End::Operator, over, Unit::Eth, None, "In the Tacit app, signed in with this provider's main key.".into());
    }

    if f.auto_shield && unshielded > 0 {
        buckets[ETH].idle = "Leave it. The provider puts what is over its gas reserve into the private pool by itself.";
    }
    Section {
        id: "btc-eth",
        title: "BTC-ETH",
        flow: "Users pay sats into **Main Bitcoin** and are paid from the **Private pool**. The provider moves those sats on to **Reverse Bitcoin** by itself while its ETH→BTC side is on. Stock only comes back when you turn sats into ETH, or when someone swaps ETH for BTC.",
        buckets,
        moves,
        open: f.open,
        healthy: f.healthy,
        warnings: vec![],
        waiting: f.waiting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Status;

    fn terms(max: u128) -> Terms {
        Terms { min: 50_000, max, available: Some(max), ..Default::default() }
    }
    fn on() -> ReverseSide {
        ReverseSide::On { terms: Terms { min: 1_000_000, max: 10_000_000, ..Default::default() }, open: Some(0), max_open: 2 }
    }
    /// At 32 ETH per BTC the largest swap, 150,000 sats, is 0.048 ETH: the pool is to hold 0.048 to 0.192.
    fn facts<'a>(cfg: &'a ReportConfig, terms: &'a Terms, reverse: &'a ReverseSide) -> Facts<'a> {
        Facts {
            cfg,
            listed: false,
            terms: Some(terms),
            reverse: Some(reverse),
            price: Some(32.0),
            pool_eth: Some(10_000_000),
            main_sats: Some(148_911),
            reverse_sats: Some(200_000),
            gas: Some(2_051_000),
            gas_reserve: 2_000_000,
            min_chunk: 2_000_000,
            auto_shield: true,
            main_address: "bc1qmain",
            reverse_address: "bc1qreverse",
            pool_account: "0xpool",
            open: Some(0),
            healthy: true,
            waiting: vec![],
        }
    }
    fn went(s: &Section) -> Vec<(End, End, u128, Option<u128>)> {
        s.moves.iter().map(|m| (m.from, m.to, m.amount, m.becomes.map(|(v, _)| v))).collect()
    }

    #[test]
    fn a_provider_in_range_has_nothing_to_do() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());

        let s = section(facts(&cfg, &own, &rev));

        assert!(s.moves.is_empty() && s.buckets.iter().all(|b| b.status() == Status::Ok), "{s:?}");
    }

    #[test]
    fn piled_up_sats_fill_the_pool_to_its_most_and_the_rest_is_spare() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());
        let f = Facts { reverse_sats: Some(500_000), ..facts(&cfg, &own, &rev) };

        let s = section(f);

        // 0.092 ETH of room is 287,500 sats, of the 400,000 over what is left there
        let from = End::Bucket(REVERSE);
        assert_eq!(went(&s), [(from, End::Bucket(POOL), 287_500, Some(9_200_000)), (from, End::Operator, 112_500, None)]);
    }

    #[test]
    fn a_listed_provider_keeps_its_sats_as_stock() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());
        let f = Facts { listed: true, reverse_sats: Some(500_000), ..facts(&cfg, &own, &rev) };
        let low = Facts { listed: true, ..facts(&cfg, &own, &rev) };

        let out = (went(&section(f)), went(&section(low)));

        // its largest swap is 0.1 ETH: 312,500 sats
        assert_eq!(out, (vec![], vec![(End::Operator, End::Bucket(REVERSE), 112_500, None)]));
    }

    #[test]
    fn with_the_reverse_side_off_the_sats_are_taken_from_the_main_address() {
        let (cfg, own) = (ReportConfig::default(), terms(150_000));
        let f = Facts { main_sats: Some(300_000), reverse_sats: Some(0), ..facts(&cfg, &own, &ReverseSide::Off) };

        let s = section(f);

        assert_eq!(went(&s), [(End::Bucket(MAIN), End::Bucket(POOL), 200_000, Some(6_400_000))]);
    }

    #[test]
    fn a_low_pool_and_low_gas_ask_for_eth_from_outside() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());
        let f = Facts { pool_eth: Some(1_000_000), gas: Some(900_000), ..facts(&cfg, &own, &rev) };

        let s = section(f);

        assert_eq!(went(&s), [(End::Operator, End::Bucket(POOL), 3_800_000, None), (End::Operator, End::Bucket(ETH), 1_100_000, None)]);
    }

    #[test]
    fn eth_waiting_at_the_account_is_moved_by_hand_only_where_the_provider_does_not() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());
        let by_itself = Facts { gas: Some(9_000_000), ..facts(&cfg, &own, &rev) };
        let by_hand = Facts { auto_shield: false, ..Facts { gas: Some(9_000_000), ..facts(&cfg, &own, &rev) } };

        let out = (went(&section(by_itself)), went(&section(by_hand)));

        assert_eq!(out, (vec![], vec![(End::Bucket(ETH), End::Bucket(POOL), 7_000_000, None)]));
    }

    #[test]
    fn without_a_price_or_the_pool_nothing_is_moved_or_called_spare() {
        let (cfg, own, rev) = (ReportConfig::default(), terms(150_000), on());
        let cases = [None, Some(0.0), Some(f64::NAN)].map(|price| Facts { price, reverse_sats: Some(500_000), ..facts(&cfg, &own, &rev) });
        let unread = Facts { pool_eth: None, reverse_sats: Some(500_000), ..facts(&cfg, &own, &rev) };

        let out: Vec<Section> = cases.into_iter().chain([unread]).map(section).collect();

        assert!(out.iter().all(|s| s.moves.is_empty()), "{out:?}");
        assert_eq!(out.iter().map(|s| s.buckets[POOL].status()).collect::<Vec<_>>(), [Status::NoRange, Status::NoRange, Status::NoRange, Status::NotRead]);
        assert!(out[0].buckets[POOL].no_range.contains("its price"), "{out:?}");
    }
}
