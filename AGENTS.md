# tacmon

<!-- This file stands alone: everything a contributor needs is here. -->

> `../shared` is an optional sibling checkout that most contributors will not have. Nothing here depends on it.

## Overview

`tacmon` is a terminal activity monitor for operators of Tacit services, in the spirit of `htop` and `k9s`: it watches what the operator runs, on the machine it runs on, and is not a view of the network. Two levels: a
**monitor** per kind of service, then that monitor's **pages**. Three monitors exist: `fast-bridge`, for a fast bridge
liquidity provider, `btc-eth`, for the same daemon run as a provider of Bitcoin for ETH, and `prover`, for the Tacit prover daemon. Every monitor is read only: it never sees a service's key and never changes a service. What needs the key, it prints as a
command for a helper in `scripts/helpers/`.

## Working Agreements

For anyone changing this repo, human or agent.

- **Ask when it is unclear.** Do not guess at intent or architecture. Working unattended, take the most reasonable reading, carry on, and write the assumption down.
- **Fit the solution to the problem.** The simplest thing that works. No flexibility that nothing needs yet.
- **Leave unrelated code alone**, but say so when you find something wrong in it, so it can be its own change.
- **Say what you are unsure of.** A small, low-risk experiment and its result is better than a confident guess.
- **Better ideas are welcome**, most of all ones that outlast the task at hand.
- **Report briefly.** Lead with the result. Length follows consequence, not effort; do not narrate the work.

## Repo Structure

| Path | |
|---|---|
| `src/main.rs` | the composition root: arguments, config, monitors, shell |
| `src/config.rs` | the TOML file: `[theme]`, `[host]` plus one section per monitor |
| `src/host/` | the machine tacmon runs on: the `Host` port, `Meters` (rates and history from its samples), the `/proc` adapter and the fixed one `--demo` uses |
| `src/fmt.rs` | formatting every monitor shares |
| `src/report.rs` | the balance report: what a monitor's section is, and how it is written as markdown and CSV |
| `src/shell/` | the terminal, the event loop, the shared keys, the frame around a monitor |
| `src/shell/monitor.rs` | the `Monitor` trait: the port every monitor implements |
| `src/shell/strip.rs` | the line under every header: the machine's CPU, memory, disk and network, as a bar or a sparkline (`[theme] meter`) |
| `src/shell/splash.rs` | the animated start screen: the Tacit mark in braille, drawn from the brand SVG's geometry |
| `src/shell/widgets.rs` | drawing pieces monitors share, so pages look like one tool: the status light, panels, tables, `flow`, which fills a header's lines, and `kv`, `fact`, `sections` and `scrolling`, which lay a page out as labelled rows in sections that scroll |
| `src/monitors/mod.rs` | `create_monitors`: the one place that lists the monitors |
| `src/monitors/common/` | what monitors share: bounded HTTP (`http`), the log follower, the bounded command runner and the record reader (`local`), lenient JSON readers and the checks on what reaches a URL or a command (`wire`), fee arithmetic and what an explorer reports (`model`), `Fut`, `QUEUE` and the `Chain` port (`ports`), how a Bitcoin transaction stands and whose turn it is to be asked about (`chain`), the pool's lock log read a round at a time (`pool`), a reader's way to its state (`feed`) |
| `src/monitors/btc_eth/` | the BTC-ETH monitor, in the same shape as `fast_bridge`: `model`, `ports`, `adapters/`, `feed`, `state`, `advisor`, `ledger`, `upkeep`, `ui` |
| `src/monitors/fast_bridge/model.rs` | the domain: no I/O, no wire formats |
| `src/monitors/fast_bridge/ports.rs` | one trait per outside capability |
| `src/monitors/fast_bridge/adapters/` | `http`, `local`, `memory`; `wire.rs` reads the provider's JSON; `mod.rs` chooses |
| `src/monitors/fast_bridge/feed.rs` | one task per port, sending events |
| `src/monitors/fast_bridge/state.rs` | what the pages draw, and what each event does to it |
| `src/monitors/fast_bridge/advisor.rs` | fee and size arithmetic, pure |
| `src/monitors/fast_bridge/ledger.rs` | the Bitcoin transactions of the swaps and the addresses as rows, and which are stuck, pure |
| `src/monitors/fast_bridge/upkeep.rs` | what keeping the provider stocked takes now, and the commands for it, pure |
| `src/monitors/{fast_bridge,btc_eth}/balance.rs` | what each account should hold and what to move where, for the balance report, pure |
| `src/monitors/fast_bridge/ui.rs` | the header, the Overview page built from the same groups, and one function per page |
| `src/monitors/prover/` | the prover monitor, in the same shape less what only a provider has: `model`, `ports`, `adapters/`, `feed`, `state`, `ui` |
| `scripts/helpers/fast-bridge` | runs tacit's upkeep tools with the provider's key: the one file here that handles a key |
| `scripts/backup-swaps.sh` | snapshots a provider's swap records: the one piece of state a provider cannot lose |
| `scripts/update-tacit.sh` | updates the tacit checkout the provider units run from (their `WorkingDirectory`) to `origin/main` and restarts them |
| `SECURITY.md` | the threat model and the numbered claims the reviews attack |
| `audits/` | the review method, the scope, the prompts and one directory per past review |
| `deny.toml` | what the dependency tree is held to |

## Commands

- `make build`, `make test`, `make fmt`, `make lint`, `make run`, `make demo`
- `make demo-video` records `docs/demo/demo.gif` and `demo.mp4`: `scripts/record-demo.py` drives `tacmon --demo` in a pseudo-terminal, `agg` renders the GIF and `ffmpeg` converts it. Re-record after a change to a page or the start screen.
- `target/release/tacmon --snapshot [monitor/]<page>` draws one page to stdout as plain text: the way to check a page without a terminal. Add `--demo` for fixed data. `--snapshot splash` prints the start screen.
- `tacmon --balance-report [DIR]` (`make balance-report DEST=…`) prints what to keep in each provider account and what to move, or writes it as `.md` and `.csv`. Add `--demo` for fixed data.
- `tacmon --print-config > config.example.toml` after changing a default.
- `make update-tacit` updates the tacit checkout the provider units run from and restarts them, after asking. It changes a service, so an agent runs it only when asked.
- `make audit-checks` runs the security checks with one right answer; `make audit` adds the adversarial reviews and writes `audits/<date>/AUDIT.md`.

## Audits

- The method, prerequisites and provenance spec are `audits/README.md`. The claims under review are `SECURITY.md`.
- The scope is `audits/SCOPE`, one file per line. A new `.rs` file goes in it, or is excluded there with a reason, in the same change: `make audit-checks` fails otherwise.
- A change that makes a claim in `SECURITY.md` untrue changes the claim in the same commit.
- A new dependency licence, a git dependency or an ignored advisory is an edit to `deny.toml` with its reason.
- `make audit` scrubs this machine's paths from what it writes (`scripts/audit-scrub.sh`). Never commit an `audits/<date>/` that step did not pass.
- Audits are append-only: a past `audits/<date>/` is never edited. A wrong finding is corrected in the next `AUDIT.md`, marked as superseding.
- A fix for a finding comes with a test that fails without it, and a row in `audits/TRIAGE.md`.

## Conventions

- **Ports and adapters, in Rust terms.** A port is a trait in the monitor's `ports.rs`. An adapter is a struct in `adapters/` built by a `create_*` function. Only `adapters/mod.rs` and `main.rs` name concrete adapters; `feed`, `state` and `ui` see ports and the model.
- **The memory adapter is the contract.** Tests substitute it for the real ones. A new port gets its memory implementation in the same change.
- **A new monitor** is a directory under `src/monitors/` with the same shape, a section in `Config`, a line in `create_monitors` and a row in `monitors::KNOWN`. Nothing in `src/shell/` changes for the monitor's sake: a change to the `Monitor` trait itself is a change to every monitor, made on its own grounds.
- **Every monitor is off by default** (`enabled = false`): each needs something of the operator's to watch, and none reads anything before it is asked to. `--demo` runs them all. With none on, `main.rs` prints `setup_help` (where the configuration goes, the line for each monitor in `KNOWN`) and exits 2.
- **What two monitors would each need a copy of lives in `src/monitors/common/`**, and only that: readers and their bounds, the checks on untrusted text, arithmetic that must not wrap. Nothing there knows a monitor's units, its model or its pages. A bound or a check is changed there once, never loosened in one monitor's adapter.
- **A monitor names its units.** `fast_bridge` counts TAC base units; `btc_eth` counts sats on Bitcoin and pool ETH (1e-8 ETH), and never adds or subtracts one from the other: a fee across the two is the provider's own figure or a dash.
- **Wire formats stay in `adapters/wire.rs`.** The provider's log messages and record fields are not a stable interface: read them leniently, and show what is not recognised as it is.
- **A failed read is `None`, never a made-up zero.** The state keeps the last value and marks the source as not answering. A failed status, or an answer missing what it must carry, is a failed read.
- **The Advisor is about being chosen, not about earning the most.** It marks the fee that matches the cheapest other provider and names a fee the app would flag as high (`advisor::HIGH_FEE_BPS`, the app's `warnFeeBps`); it never recommends raising a fee. The `btc_eth` Advisor also says what a swap costs by the provider's books and from what size the fee covers it: as what covering it would take and what that does to being picked, never as a fee to set.
- **Every monitor has its Overview on 1 and its log on 2, and its header is short.** The header says what the service can do now and whether anything is wrong; the Overview page says the rest in one pane that scrolls, a section a direction and a figure a line, the first two sections side by side where the terminal has the room (`widgets::fact`, `sections` and `scrolling`). It holds no log: warnings are the Log page's `w`. What a service works through has page 3 to itself (Swaps, Proofs). Both provider monitors keep Market, Advisor, Maint and Tx on keys 5 to 8, and a page one of them alone has (Demand, Books) goes on 4; `prover` puts its own (Mining, Idle) on 4 and 5. In the provider monitors the pages they share keep the same headings, hints and wording (`min` and `max`, `cheapest`).
- **The board carries every pair.** An ad or a want is this provider's market only when its asset is the one `/info` names; `State::sift` keeps those and counts the rest.
- **TAC amounts come from swap records, never from the chain.** An explorer sees sats; a row no swap names shows sats and says a note may ride on it.
- **What an explorer is asked is bounded and said.** Two addresses, the transactions of `ledger::MAX_SWAPS` swaps, `chain::MAX_LOOKUPS` by id a round, none again once `ledger::SETTLED` deep, and whether a note sent away from the main address is spent for `feed::MAX_AWAY` transactions a round, taking turns, none again once it is. The Ethereum RPC is asked for the pool's lock log over at most `pool::POOL_LOOKBACK` blocks, by contract and topic only: whose a lock is gets decided here, from the swap record's leaf, and never by a filter sent to the node. A new kind of request is a change to claim 4 in `SECURITY.md`.
- **The balance report moves nothing on a figure it does not have.** An unread balance is `None` and `NOT READ`, a lower bound says "at least", and no text from outside goes into a report. Its ranges come from the provider's own terms and `[report]`; a fixed figure is a named constant with where it comes from, and is in `docs/balance-report.md`.
- **Amounts from outside never wrap or truncate.** Sum with `model::total`, multiply through `model::fee_on`, narrow with `try_from`.
- Amounts are TAC base units (8 decimal places) in `u128`; format them with `model::tac`.
- Nothing leaves the machine that the operator did not configure.
- **Swapping what is behind a port touches one directory.** If changing a transport or a data source forces edits in `feed`, `state` or `ui`, the port is leaking: fix that first.
- **The first adapter is a working local one, not a mock.** Tests swap an adapter, never the network, the clock or the filesystem. Reaching for heavy mocking means the boundary is in the wrong place.
- **Keep what is public small.** `pub` only where another module needs it. Shared types live in one place.
- **Set the pattern before the second copy.** The next monitor follows `fast_bridge`'s shape; change the shape for both rather than fork it.
- Tests are Arrange-Act-Assert, with a blank line between the three.

### Comments

- Say why, not what. Code that reads clearly needs none.
- Write down what the types do not show: a convention relied on, an ordering that matters, a failure swallowed on purpose, a fallback.
- One line where possible. No section banners. Doc comments (`///`) for what other modules call, not for private helpers.

### Documentation

A change is not done until the documents describing what it changed are updated in the same change: `README.md`, the monitor's guide (`docs/fast-bridge.md`, `docs/btc-eth.md`, `docs/prover.md`), `docs/balance-report.md`, this file, `SECURITY.md`, `config.example.toml`. The README is the short version: what a monitor's page, setting or command does in detail goes in the monitor's guide under `docs/`. A change that touches none of them can say so.

## Commits

- **Conventional commits:** `feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`, with an optional scope (`fix(advisor): …`). A breaking change takes `!` and a `BREAKING CHANGE:` footer saying what changed and how to migrate.
- **Subject under 72 characters.** For a small change that is the whole message.
- **A body only when the subject is not enough:** a sentence or two of why. Not the diff, not what was tried first, not how it was verified.
- Point at updated documents where it helps: `See: SECURITY.md`.
- Commits carry no `Co-Authored-By:` line. An agent commits or pushes only when asked.
- Contributors work on a branch and open a pull request. CI (`.github/workflows/ci.yml`) runs `make lint`, `make test` and a locked release build on every pull request; all three must pass.
- **Hooks check and report; they never rewrite files.** `scripts/pre-commit.sh` runs `cargo fmt --check` and clippy. Run `make fmt` yourself. `scripts/commit-msg.sh` refuses a subject with no type or over 72 characters, and a `!` without its footer.
- **Nothing private in a tracked file:** no keys, tokens, RPC URLs with credentials, or personal details. A hook scans each commit for secrets.
- **A plain clone must work.** A tracked file may reach for `../shared`, but a missing checkout is a no-op, never a failure. Without it `make init` installs the devbox packages and the git hooks itself.

## Gotchas

- `make audit` starts other agents in this tree and refuses to run while `.audit-leg/` exists.
- Port methods return boxed futures (`ports::Fut`) so the traits stay object-safe; `async fn` in a trait would not be.
- `Monitor::start` and `LogFeed::start` spawn tasks, so they must be called inside the tokio runtime.
- The provider's log is read through `journalctl` by default; the swap records need read access to the provider's `dataDir`, `swaps/` and `reverse/swaps/` both.
- A swap's direction decides its phases, when it counts as paid (reverse: at `claimed`, before the bridger takes the note) and which way `pays` and `gets` run. Use `Swap::paid` and `Swap::closed`, never a phase name.
- `--snapshot` output has no colour, so a colour-only change cannot be checked with it.
- `agg` needs a font with braille glyphs or the start screen records blank: pass one in `AGG_FLAGS` (DejaVu Sans Mono has none; DejaVu Sans as a fallback does).
- A command the Maintenance page prints is built only from values `wire.rs` held to hex, decimal or bech32. A new value in one gets the same check, and a test with shell characters in it.
- What needs the key comes through the `Inventory` port, behind `status_cmd`, and the `SilentCheck` port, behind `normalize_cmd`: a child process holds the key, tacmon reads its output. The only argument tacmon ever adds to either is `--txid <64 hex>`, which keeps the tool a dry run. Nothing is flagged as a silent send by its shape on the chain: only on that tool's word. Never read `FB_LP_KEY` or the environment file in the crate.
- tacit's upkeep tools exit silently when started through a symlinked path: the helper `cd`s to the real path first.
- `[shared]` is for a setting more than one monitor has under the same name and that is empty by default: empty is how a monitor says it has none of its own. A setting with a default of its own (`boards`) cannot be shared that way.
- `prover.pool_api` is the prover monitor's one outside read and is empty by default. What it sends is in claim 4: a new path, or anything of the operator's in a request, changes that claim.
- `prover.unit_cmd` runs every `refresh.files_secs` through `common::local::run_once`, which bounds a run's output and time: use it for any command run to completion, and `follow` for one that is followed.
- The prover is sent GETs only. Its `/mine`, `/helpdesk` and `/ceremony` take a POST that switches a job, and `/prove` one that starts a proof: no adapter may send either, and a new path read is a change to claims 2 and 4 in `SECURITY.md`.
- The prover runs as a systemd user unit, so its log needs `journalctl --user`, and `-o short-unix` for the times: its own lines carry none.
- The prover's API has no list of proofs. The tables are built from its log lines, read by their words in `prover/adapters/wire.rs`: a reworded line shows in the Log page as it is and stops counting as a proof.
- Only `timing.json` and `ceremony/log` are opened in the prover's directory. `pool-lease.json` beside them holds a lease token: never read it.
- The machine strip belongs to the shell, not to a monitor: it describes the machine, whichever service is in front. Disk traffic is every whole disk's (partitions, loop, zram and device-mapper left out), not the `[host] disk` filesystem's alone: on btrfs and overlay roots a path does not lead to one device.
- `config.example.toml` is generated: edit the defaults in the `config.rs` files, not the file.
