# DNZN // TACMON

A terminal activity monitor for operators of Tacit services.

by **Ðenizen.** // dxnzn.wei

`tacmon` is for operators: it watches the services **you run** for [Tacit](https://tacit.finance), on the machine you run them on, in the spirit of `htop` and `k9s`. It is not a way to watch Tacit in general: without a service of your own beside it, it has nothing to show. See [Who It Is For](#who-it-is-for).

It has a **monitor** per kind of service, each with its own **pages**: one for a fast bridge liquidity provider, one for a provider of Bitcoin for ETH, and one for the Tacit prover ([Monitors](#monitors)). Every monitor is read only: it never sees a service's key and never changes a service. Where keeping a service stocked needs the key, it prints the command and a separate tool runs it.

![tacmon running on its demo data: the start screen, each page of the fast bridge monitor, then the BTC-ETH overview and the prover's pages](docs/demo/demo.gif)

## Who It Is For

| | |
|:---|:---|
| **For** | someone running a Tacit service who wants its state on one screen: what it holds, what it is doing, what needs attention |
| **Not for** | watching the Tacit network, another operator's service, or your own bridges as a user. For those, use the app at [tacit.finance](https://tacit.finance) |

`tacmon` reads a service's own log, local API and records, so it runs **on the same machine as the service**, as a user allowed to read them. The public board is the only thing it reads from elsewhere, and it shows that from your service's point of view: your ad, your rivals, the bridges you could take.

Every monitor is **off until you turn it on** in the configuration, because each needs something of yours to watch. Run with none on and `tacmon` says where the configuration goes and which line turns each monitor on ([Configuration](#configuration)).

`tacmon --demo` runs every monitor on made-up data and needs none of this. It is the way to look before you run anything.

## Release Info

### Project Status

| STATUS | VERSION | MONITORS |
|:---|:---|:---|
| `pre-mvp` | `0.1.0-alpha` | `fast-bridge`, `btc-eth`, `prover` |

This is pre-release software. Each monitor has been checked against made-up data (`--demo`) and one live service: a fast bridge provider, a BTC-ETH provider that had not yet taken a swap, and a prover that was mining with nothing to prove. The interactive screen has had little use beyond that.

**Alpha software is alpha, act accordingly.** See [Disclaimer](#disclaimer).

### Disclaimer

Alpha software. No warranty. What `tacmon` shows is read from a provider's log, its local API, its swap records and the public board, none of which is a stable interface, so a figure can be stale or wrong after a provider update. Check a number against the provider itself before moving funds on it. The Advisor page describes what is waiting on the board now; it is not a forecast and not financial advice.

## Monitors

Each is off until you turn it on in `~/.config/tacmon/config.toml`. Set up the way its guide describes, the two lines are the whole configuration. The guide has the rest: what it reads and assumes, every page, and the settings.

### Fast Bridge

One fast bridge liquidity provider, both directions: its capacity, swaps, fees, where it stands on the board, and the commands that keep it stocked.

```toml
[fast_bridge]
enabled = true
```

**[The fast bridge monitor](docs/fast-bridge.md)**

### BTC-ETH

One provider of Bitcoin for ETH, both directions: what it can take, its swaps and books, its price, and where its fee stands among the others.

```toml
[btc_eth]
enabled = true
```

**[The BTC-ETH monitor](docs/btc-eth.md)**

### Prover

The Tacit prover on this machine: what it is proving and how far along, the proofs it has made, its mining and salt grinding, and the memory it has to work in.

```toml
[prover]
enabled = true
```

**[The prover monitor](docs/prover.md)**

In every monitor `1` is the Overview and `2` the log; `m` switches monitor when more than one is on.

## Requirements

| | |
|:---|:---|
| **System** | Linux with systemd, on the machine the services run on. A service run another way works once its monitor's `log_cmd` points at its log |
| **Access** | No root. Read access to each service's journal and data directory: running `tacmon` as the user the services run as covers both |
| **Network** | None for the services themselves. HTTPS to the public board for the provider monitors, and to whatever outside service you configure |
| **To build** | A stable Rust toolchain (1.85 or newer) and a C compiler. There are no packaged releases yet |
| **Checked on** | Linux on x86-64 (CI) and arm64. macOS and Windows are untried |
| **Terminal** | UTF-8 and 256 colours. A font with braille glyphs for the start screen (`--no-splash` skips it). OSC 52 for `c` and `enter` to copy: kitty, WezTerm, iTerm2, Alacritty, foot and Windows Terminal document it; tmux needs `set -g set-clipboard on` |
| **Terminal size** | 80 × 24 works: headers wrap, Overview scrolls, tables drop their rightmost columns. 140 × 30 shows every table whole. 150 × 40 is ideal: all of Overview at once |

## Usage

There are no packaged releases yet. Build it with a Rust toolchain: `make build` leaves the binary at `target/release/tacmon`.

```bash
tacmon                        # Watch the services on this machine: the monitors your configuration turns on
tacmon --demo                 # Made-up data: nothing is read from this machine or the network
tacmon --snapshot swaps       # One page as plain text, for scripts and bug reports: PAGE or MONITOR/PAGE
tacmon --balance-report       # What to keep in each provider account, and what to move where (add DIR for .md and .csv files)
tacmon --no-splash             # Skip the animated start screen
tacmon --print-config         # The effective configuration, as TOML
```

### Configuration

`~/.config/tacmon/config.toml`, or `--config FILE`. [`config.example.toml`](config.example.toml) is every setting at its default, and `tacmon --print-config` writes the same.

With no monitor on, `tacmon` reads nothing: it prints where the configuration goes and the lines for each monitor, and exits with status 2.

`[shared]` holds the outside services the two provider monitors can both use, so they are written once. A monitor's own setting wins where it is set:

```toml
[shared]
btc_explorer = "https://blockstream.info/api"
eth_explorer = "https://etherscan.io"

[fast_bridge]
enabled = true

[btc_eth]
enabled = true
btc_explorer = "https://mempool.space/api"   # this monitor's own wins
```

Under every monitor's header is a line about this machine: CPU, memory, the space on the disk holding `[host] disk` (`/` by default), the disks' reads and writes, and network in and out. `[theme]` sets how it looks: `meter = "bar"`, `"spark"` for the last few seconds as a sparkline, or `"off"`, which also stops it reading anything; and `icons = "plain"` words or `"nerd"` for a Nerd Font's glyphs.

```toml
[theme]
meter = "spark"
icons = "nerd"

[host]
disk = "/var/lib"
```

Nothing leaves the machine that you did not configure. Every setting that asks an outside service for something, or runs a command with a provider's key, is empty by default, and each monitor's guide says what it sends.

## Security

tacmon is read only: the binary never sees a key, signs nothing and writes nothing. The one script that handles a key, `scripts/helpers/fast-bridge`, is run by hand (and by tacmon only in its two read-only forms, where you configure them) and reviewed with the code. It is reviewed by its own developer, not by an outside firm, and the work is in the open so it can be checked:

- [SECURITY.md](SECURITY.md) states the threat model and eleven claims, each with what holds it up.
- `make audit-checks` holds the dependency tree to RustSec advisories, a licence list and crates.io only, and the crate to no `unsafe`.
- `make audit` has language models from different labs attack those claims independently, and records what ran and what they found in [`audits/`](audits/README.md).

## Documentation

| DOCUMENT | DESCRIPTION |
|----------|-------------|
| [Working Conventions](AGENTS.md) | Repo structure, commands, conventions and gotchas for contributors, human or agent |
| [Example Configuration](config.example.toml) | Every setting, at its default |
| [The Fast Bridge Monitor](docs/fast-bridge.md) | What it reads and assumes, its pages and settings, transactions, Maintenance, running the provider as a service, and what of the Ethereum side can be shown |
| [The BTC-ETH Monitor](docs/btc-eth.md) | What it reads and assumes, its units, pages and settings, and what it does not show yet |
| [The Prover Monitor](docs/prover.md) | What it reads and assumes, its pages and settings, and what it does not show yet |
| [The Balance Report](docs/balance-report.md) | How much to keep in each account, how that is worked out, and the CSV's columns |
| [Security](SECURITY.md) | What tacmon is trusted with, the threat model, and the claims the reviews attack |
| [Audits](audits/README.md) | How the self-review works, its limits, and every past review |

## Development

### Common Helpers

```bash
make init           # Initialize the development environment (devbox, git hooks)
make build          # Build the release binary (target/release/tacmon)
make test           # Run the tests
make lint           # Check formatting and run clippy, as the pre-commit hook does
make run            # Run tacmon against the services on this machine
make demo           # Run tacmon on made-up data
make demo-video     # Record docs/demo/ (GIF and MP4) from the demo
make backup DEST=…  # Snapshot the provider's swap records to another disk (scripts/backup-swaps.sh)
make update-tacit   # Update the tacit checkout the provider units run from, and restart them
make balance-report # What to keep in each account and what to move; DEST=<dir> writes .md and .csv there
make audit-checks   # Security checks: advisories, licences, sources, unsafe, clippy, tests
make audit          # The checks, then adversarial reviews, reconciled into audits/<date>/AUDIT.md
make help           # List every command
```

Ports and adapters: a monitor's state and pages depend on its ports, never on where the data comes from, and an in-memory adapter backs the tests and `--demo`. See [Repo Structure](AGENTS.md#repo-structure).

## Credits

[Tacit](https://tacit.finance) and its fast bridge ([source](https://github.com/src-company/tacit)) are by Src Co / z0r0z; `tacmon` only watches them. The terminal interface is built on [ratatui](https://ratatui.rs).

## Development Team

| Name | GPG Key | GitHub | EOA |
|:-----|:--------|:-------|:----|
| Ðenizen. | [`0DC6C60CFBD5E456`](https://keys.openpgp.org/search?q=CD435BB6A7BED718D95616450DC6C60CFBD5E456) | [`dxnzn`](https://github.com/dxnzn) | [`0x3578...902B`](https://etherscan.io/address/0x357836fFcB45307FA7ff2A574F505753c961902B) *dxnzn.wei* |
| Elanik. | [`70B6B0BB5F26178A`](https://keys.openpgp.org/search?q=DC49D48844590FA752780FFE70B6B0BB5F26178A) | [`elanikk`](https://github.com/elanikk) | [`0x5A15...C50d`](https://etherscan.io/address/0x5A158aF8DC28FE756dB81Ef669e4Db2536bBC50d) *elanik.wei* |
| Lakos. | [`591DE0ECA387697A`](https://keys.openpgp.org/search?q=B7EABCBD80422BCC1AE0B23F591DE0ECA387697A) | [`lakkoss`](https://github.com/lakkoss) | [`0x9a54...4529`](https://etherscan.io/address/0x9a5489bB67d68ABABdA050A3b52d4F98Fe224529) *lakos.wei* |

## License

MIT — see [LICENSE](LICENSE).
