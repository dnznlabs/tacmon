# Security

`tacmon` is pre-release software reviewed by the people who wrote it. No outside firm has audited it. What is
here is the reasoning, the checks and the review records, so the claims can be checked rather than taken on trust.

## Reporting a problem

Open an issue on the repository. The tacmon binary holds no keys and changes nothing, so a problem in it is best fixed
in the open. A problem in `scripts/helpers/fast-bridge` or `scripts/tacit-setup.sh`, which do handle a provider's key,
may be worth reporting privately first. A pull request with a test that fails without the fix is better still.

## What tacmon is trusted with

It watches a service that holds funds. It never holds them itself.

| It does | It never does |
|---|---|
| reads each watched provider's local API, swap records of both directions and log | read, ask for or store a private key |
| reads the public board over HTTPS | sign or send a transaction |
| optionally asks one Ethereum RPC for one balance, and for the pool contract's log of locks | write to the provider's data directory, or to any file |
| optionally asks one Bitcoin explorer what is unspent and what has happened lately at the provider's two addresses, how its recent swaps' transactions stand, and the going fee rate | call the provider's write endpoints |
| runs the log command, and the status and normalize commands where they are set, that the operator configured; the normalize command only with `--txid <id>` added, which is its dry run | run a command with `--send`, or any command the operator did not configure |

`scripts/helpers/fast-bridge` is the exception to the left-hand column, kept outside the binary. It is a shell script the
operator runs by hand. It reads `FB_LP_KEY` from the provider's environment file and gives it to tacit's own upkeep tools
(`tools/lp-run.sh`) in their environment, never on a command line or to the terminal. Every one of those tools that
sends is a dry run until it is run again with the token that dry run printed.

`scripts/tacit-setup.sh` is the other script that handles a key, and is no part of the binary either: the operator
runs it once, as root, to set a server up. It takes a provider's key typed without echo, or makes one with
`openssl rand`, holds it to 64 hex digits, and writes it once: `FB_LP_KEY` into an env file only root reads, or
`provider.key` readable by the service user only. It never reads a key back, never replaces one that is there, and
puts none in an argument, in its output or in the answers it keeps (`/etc/tacit/setup.conf`). What it downloads it
checks before use: Node.js against the release's own checksum file, the prover against the sha256 pinned in the Tacit
checkout. The checkout itself is whatever `TACIT_REPO` serves at `TACIT_REF`, over HTTPS: the code a provider then
runs with its key is Tacit's, taken on that trust.

`status_cmd`, empty by default, is the one way tacmon gets what only the key can read: the TAC at the reverse address.
tacmon starts the helper's read-only `status` as a child process and reads what it prints. The key is read and used in
that child, never in tacmon's own process: tacmon does not open the environment file, and does not pass the key on.

`normalize_cmd`, empty by default too, is the other: whether a note that left the main address paid the reverse key
silently. tacmon starts the helper's `normalize` with `--txid <id>` added, the id held to 64 hex digits, and never
`--send` or `--confirm`: without those the tool reads and sends nothing. The id comes from the explorer's list of the
main address, and only for a transaction that spends a note-sized coin of that address, which takes the provider's
key to make: nobody else can have tacmon start the tool. It runs once for each such transaction, and again only for
one it gave no answer for, ten minutes later.

The `btc-eth` monitor watches a provider whose key Tacit's setup keeps in a file in its data directory
(`provider.key`). tacmon opens the records in `swaps/` and `reverse/swaps/` under that directory, lists `quotes/` and `reverse/quotes/` for the names and times of their files without opening one, and touches no other path in it. That
monitor starts no command but its `log_cmd`. The commands its Maintenance page prints (Tacit's setup and shield tools, `systemctl`, an editor, this checkout's backup) are printed and copied, never run. The setup tool reads the key itself, and the shield command has the operator's own shell read the key file into that tool's environment: the command names the file's path, and tacmon never opens it. Where its own `btc_explorer` is set it asks that explorer for the
latest transactions and the unspent coins at the provider's two addresses, for its recent swaps' transactions by
id, and for the going fee rate; it does not ask whether an output is spent.

The `prover` monitor watches the Tacit prover, which holds no funds: it holds a lease on a pool job, and an address
the points go to. tacmon sends it four requests, each a `GET` (`/health`, `/mine`, `/helpdesk`, `/ceremony`). Three
of those paths also take a `POST` that switches a job on or off, and `/prove` takes one that starts a proof; tacmon
has no code that sends a `POST` to the prover. In the prover's directory it opens `timing.json` and `ceremony/log`
and nothing else: the pool lease kept beside them carries a token and is never read. It reads `/proc/meminfo` for
the machine's memory. It starts its `log_cmd` and, every ten seconds by default, its `unit_cmd`, which is
`systemctl show` unless the operator names another. It asks nothing outside the machine unless `pool_api` is set,
and then sends that API one `GET /prover/pool` a minute, with no address in it.

The strip under every monitor's header reads the machine itself, once a second: `/proc/stat`, `/proc/meminfo`,
`/proc/diskstats` and `/proc/net/dev`, and the size and free space of the filesystem holding `[host] disk` (`/` by
default), asked of the kernel with `statvfs`, which opens nothing on it. With `[theme] meter = "off"` it reads none of
them, and `--demo` reads none either.

## Threat model

**Trusted:** the operator, the machine, the config file and the command line. The config names a command to run
(`log_cmd`), so anyone who can edit it can already run code as the operator; it is as trusted as a shell profile.

**Not trusted:** everything tacmon reads at run time.

| Source | Who controls the bytes |
|---|---|
| the board (`/ads`, `/wants`) | anyone on the internet: ads and wants are posted without permission |
| the provider's log and swap records | the provider, but they carry values a counterparty supplied |
| the provider's local API | whatever answers on that port |
| the Ethereum RPC | the RPC's operator |
| the Bitcoin explorer | the explorer's operator |
| what `status_cmd` prints | tacit's status tool, which reads the pool and the explorers |
| the prover's local API | whatever answers on that port |
| the proof pool's API (`pool_api`) | the pool's operator |
| what `unit_cmd` prints, the files read under `/proc` and `statvfs` | the service manager and the kernel |
| the prover's log, `timing.json` and `ceremony/log` | the prover and the ceremony's tool, but they carry what the pool, the help desk and the ceremony's coordinator said |

**What an attacker could want**, most serious first:

1. **To make the operator act on false numbers.** A monitor that shows a healthy provider when it is not, or a
   wrong fee, balance or deadline, costs real money without touching a key.
2. **To run code or write to the terminal.** Text from the board or a log reaching the terminal with its control
   characters intact could rewrite the screen or worse.
3. **To take the monitor down.** A crafted answer that panics it, hangs it or exhausts memory blinds the
   operator at the moment a swap needs attention.
4. **To learn something.** What tacmon sends out says which provider is being watched and from where.

## The claims

These are what the review is told to break. Each names what holds it up.

| # | Claim | Held up by |
|---|---|---|
| 1 | The binary reads, requests and stores no private key, and opens no file in a provider's data directory but its swap records; of its quotes (`btc-eth`) it reads the files' names and times only. In the prover's directory it opens `timing.json` and `ceremony/log` and no other path, so never the pool lease. Of the machine it opens `/proc/stat`, `/proc/meminfo`, `/proc/diskstats` and `/proc/net/dev`, and of `[host] disk` it asks only the filesystem's size. `scripts/helpers/fast-bridge` reads the provider's, and passes it only to the environment of the tacit tool it runs. `scripts/tacit-setup.sh` writes a provider's key once, where the provider reads it, and never reads one back. | review; there is no code path in the crate that takes one |
| 2 | Nothing is written to disk and no service is changed: every request is a read. The prover, whose paths also take a `POST` that changes it, is only ever sent a `GET`. | a test of what the prover is sent; review |
| 3 | No `unsafe` in this crate. | `#![forbid(unsafe_code)]`, enforced by the compiler; `make audit-checks` |
| 4 | The only outbound connections are to hosts in the config, through a proxy where `HTTP_PROXY`, `HTTPS_PROXY` or `ALL_PROXY` names one. A redirect is never followed and its body is never read as an answer. The explorer (each monitor's own `btc_explorer`) is sent the provider's main and reverse addresses and the ids of the Bitcoin transactions its 50 most recent swaps name, with, from `fast-bridge` only, the ids of transactions it listed at the main address itself when asked whether an output of one is spent, and nothing else; only an address that reads as one, or 64 hex digits, goes into its URL. The RPC is sent the pool account, for its balance (by either monitor, each to its own `eth_rpc`, and by `btc-eth` only an account that reads as an address), and where `pool_contract` is set the pool contract's address, one event's topic and a range of blocks: no leaf, swap id or hash of the provider's. `eth_explorer` is never connected to. The `prover` monitor connects to its `url`, with `GET /health`, `/mine`, `/helpdesk` and `/ceremony`, and where `pool_api` is set to that, with `GET /prover/pool`; it sends nothing of the operator's in any of them. A setting under `[shared]` is each monitor's own wherever its own is empty, so it sends what each enabled monitor would. `--demo` makes none. | tests; review |
| 5 | The only processes started are each enabled monitor's `log_cmd` and, where set, `status_cmd`, `normalize_cmd` and the prover monitor's `unit_cmd`, each with its arguments passed as a list and never through a shell, with no stdin, a status run's output held to 64 KiB and three minutes, a normalize run's to 64 KiB and ten, and a unit run's to 64 KiB and ten seconds. To `normalize_cmd` tacmon adds `--txid` and 64 hex digits, and nothing else. | tests; review |
| 6 | TLS is rustls with the platform's certificate checks; there is no way to switch verification off. | `deny.toml` bans other TLS stacks; review |
| 7 | Untrusted text cannot move the cursor, change colours or otherwise control the terminal. The one escape tacmon writes itself is OSC 52, to copy a Maintenance command or a transaction's explorer link: its text is built only from the values claim 11 holds and, for a link, the explorer address or site in the config, stripped of control characters other than newlines, capped at 8 KiB, and sent base64-encoded. | a test that draws control characters; review |
| 8 | No input from an untrusted source can panic the process, hang it or grow memory without bound: an answer is refused over 256 KiB (an address's transaction list over 1 MiB), a log line is cut at 64 KiB, a swap record is skipped over 1 MiB and a link is never read as one, either of the prover's two files over 1 MiB or behind a link is a failed read, readers wait on bounded queues, and amounts that would overflow stop at the largest value. | tests; review; the `panic-surface` report lists every place a panic could start |
| 9 | A read that fails shows as failed. A stale or missing value is never drawn as a fresh one: a failed status or an answer without terms is a failed read, a figure nothing has reported is a dash and never a zero, and a figure taken from the log says so and gives its age. | tests; review |
| 10 | Dependencies come from crates.io, carry no known advisory, and use permissive licences. | `cargo-deny` against `deny.toml` |
| 11 | A command the Maintenance page prints carries nothing a shell would read as more than a word: transaction ids are 64 hex digits, addresses lower-case bech32, amounts and output numbers decimal. Anything else from a source is dropped, not quoted. The `btc-eth` monitor's commands carry nothing read from a provider, a board or a chain at all: only where the provider is by the operator's own config (`data_dir`, the unit `log_cmd` names, the port in `lp_url`), each written bare where every character is plain and in single quotes where one is not. | tests; review |

A claim that turns out false is a finding. The latest review says which ones held.

## How it is checked

- **`make audit-checks`** runs the checks with one right answer: RustSec advisories, licences, banned crates and
  sources through `cargo-deny`, the lockfile, `forbid(unsafe_code)`, clippy, the tests, and that every source
  file is in the review scope.
- **`make audit`** runs those, then independent adversarial reviews of every file in `audits/SCOPE` by language
  models from different labs, and reconciles them into `audits/<date>/AUDIT.md` with a record of what ran.
- Every commit is scanned for secrets by a pre-commit hook.

The method, its limits and every past review are in [`audits/`](audits/README.md).

## What this does not cover

- The services tacmon watches, and the machine it runs on.
- An attacker who can already edit the config file or the binary.
- **Another user on the same machine.** Whatever answers on the provider's port is believed, so a local user who
  takes that port while the provider is down can show a healthy one. The same holds for the prover's port. Run the
  services and tacmon on a machine you do not share.
- **An ad posted under your key.** The board checks no signature. tacmon says when more than one ad uses the
  provider's key and does not take its name from one that carries other terms, but it cannot remove it.
- **The pool's own count.** With `pool_api` set, how much work the pool has is what that API says, unchecked.
- **The prover's own word.** What it is doing, what it has proved and why a job is not running are the prover's
  figures, from its API and its log. The tables of proofs are read from log lines by their words, which are not a
  stable interface: a reworded line is still shown in the log, and stops being counted as a proof.
- **The provider's own books.** The `btc-eth` monitor's fees, costs, losses, net, notes and price are the
  provider's figures, from `/info` and its log, shown as its count. tacmon does not recompute them from the
  chain, and a swap's fee is read from a log line: it is a dash where the log read does not reach.
- **A false ad or a false want.** tacmon verifies no signature on either, and anyone can make a key. The Advisor compares only against
  ads that could take the same bridges and names the one it compares with, but a careful false ad still moves
  its advice, and false wants still move the demand it reports. Treat both pages as what the board says.
- **Text that only looks wrong.** Control characters never reach the terminal, but invisible and
  direction-changing Unicode characters in a name do.
- **A false coin from the explorer.** The Maintenance page believes what the explorer lists. The commands it prints
  are dry runs, and the tools they run check every coin named against the explorers themselves before spending it,
  so a false coin ends in an error, not a send. A false list can still hide a coin or suggest a move that is not
  needed.
- **An address's transaction list pushed over its limit.** The list carries every input's witness, so anyone can pay
  dust to an address from transactions large enough to put its latest 75 over 1 MiB. The read then fails, and shows as
  failed, until newer transactions push them out; swap transactions are still asked about by id meanwhile.
- **A false status from the explorer.** The Transactions page believes what the explorer says of a transaction: it
  can call a confirmed one stuck, or a stuck one confirmed. It moves nothing on that word; a bump is the operator's,
  through a tool that reads the chain itself.
- **A false log from the RPC.** A pool lock's row believes the RPC: it can show a lock that was never made, hide one
  that was, or give the wrong depth. Only entries from the configured contract, of the lock event and laid out as
  it is are read, and an answer over 1 MiB is a failed read, but the node's word is not checked against another.
  The Maintenance line about a missing lock rests on the same word.
- **What the normalize tool says, read by its words.** A silent send is flagged from three sentences tacit's tool
  prints, which are not a stable interface. If one is reworded, the tool's answer reads as no answer and the
  Maintenance page says so; it is not read as "nothing to move". A verdict of "none of it is this key's" is kept for
  the run, so the tool is only asked about a transaction two blocks deep.
- **Which output of a take holds its TAC.** That takes the key to tell. The page names every note-sized output of a
  take and leaves the choice to `fund`, and counts a take only while all its outputs are unspent.
- Bugs in dependencies that no advisory describes yet.
- Whether a number is *right*: the reviews look for ways to make tacmon show something false, not for errors
  in the provider it is reading.
