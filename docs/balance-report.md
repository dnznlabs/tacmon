# The Balance Report

What each account of your providers holds, the least and the most to keep there, and what to move where. Run it weekly,
or whenever a provider says it is low.

```bash
tacmon --balance-report                  # markdown, to the terminal
tacmon --balance-report ~/tacit-reports  # two files there: balance-report-<UTC time>.md and .csv
make balance-report DEST=~/tacit-reports # the same, from a checkout
```

It covers each provider monitor that is on (`fast_bridge`, `btc_eth`). It moves nothing and needs no key. It is done as
soon as every source you have set up has answered, usually in seconds and within 200 at most (`--wait`). After five
seconds it says on stderr what it is still waiting for.

## Reading It

**Do this now** is the whole job, for each provider what goes into an account that is too low first. **Spare money** is what is over what the
provider needs: take it out or leave it. Then each provider has a table with a line for each account and asset:

| Status | |
|---|---|
| `OK` | in its range. It may still be topped up, where money has come in that does nothing where it is |
| `TOO LOW` | the provider turns users away, or will soon |
| `TOO HIGH` | money sitting where it earns nothing |
| `NOT READ` | no figure, and what to set to have one. Never taken as zero, and nothing is moved on it |
| `NO RANGE` | the balance was read, but not the provider's terms or price, which say how much to keep. Nothing is moved on it either |

"At least" marks a figure that is only bounded from below: the TAC at Main Bitcoin takes the key to count, so it is
what the records of finished swaps show is still there, and a provider never says it can take more than its largest swap.

Addresses are shortened. Copy a whole one from the Overview page. Amounts leave out network, bridge and exchange fees.

## How Much to Keep

Stock is counted in swaps of the largest size the provider offers (`quote.maxAmount`), so the ranges follow its own
configuration:

```toml
[report]
min_swaps = 1   # under this many, too low
max_swaps = 4   # filled up to this many from what has come in; the rest is spare
```

### TAC Bridge

| Account | Keep |
|---|---|
| Main Bitcoin, TAC | nothing: it fills the private pool to its most, then Reverse Bitcoin, and the rest is spare. Less than the smallest swap is left alone |
| Private pool, TAC | `min_swaps` to `max_swaps` of the largest swap |
| Reverse Bitcoin, TAC | the same, of the reverse side's largest. Nothing while that side is off |
| Main and Reverse Bitcoin, sats | 14,600 to 73,000: four to twenty swaps' Bitcoin fees |
| Ethereum account, ETH | 0.01 to 0.05, for gas |

### BTC-ETH

| Account | Keep |
|---|---|
| Main Bitcoin, sats | up to 300,000: the provider moves them to Reverse Bitcoin itself, from 150,000. With the reverse side off, as Reverse Bitcoin below |
| Private pool, ETH | `min_swaps` to `max_swaps` of the largest swap, at the provider's own price |
| Reverse Bitcoin, sats | up to 250,000; over that all but 100,000 is to be sold for ETH, which fills the private pool to its most |
| Ethereum account, ETH | half the provider's gas reserve, to the reserve and the least it would shield |

The Tacit site offers ETH→BTC only from providers it names, so for any other the sats at Reverse Bitcoin only pile up.
If yours is named, set `btc_eth.reverse_listed = true`: they are then stock, kept at `min_swaps` to `max_swaps` of that
side's largest swap.

## What It Needs

| Setting | For |
|---|---|
| `btc_explorer` | everything at a Bitcoin address |
| `eth_rpc` | the ETH at the Ethereum account (`btc-eth` can say it itself) |
| `fast_bridge.status_cmd` | the exact TAC at Reverse Bitcoin. Without it, what the provider says it can sell |

What each sends out is in [SECURITY.md](../SECURITY.md): the report asks nothing the provider monitors do
not, and starts no other monitor.

## The CSV

A row for each account and asset. Amounts are bare numbers in the row's `asset`; a blank is a figure that was not read.

| Column | |
|---|---|
| `generated_at` | UTC, the same for every row of a run |
| `provider`, `account`, `address`, `asset` | which money |
| `status` | as above |
| `holds_now`, `holds_at_least` | what is there, and `yes` where that is a lower bound |
| `keep_min`, `keep_max` | the range |
| `move_out`, `spare`, `add` | what is to leave for another account, what is spare, and what is to arrive |
| `what_to_do` | the same in words |

The files are readable by you only, as is the directory where the run makes it, and a run never writes over an earlier one. They say what you hold: keep them private.
