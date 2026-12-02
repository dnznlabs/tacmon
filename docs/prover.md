# The prover monitor

`tacmon`'s monitor for the Tacit prover (`tacit-prover`) on this machine: the daemon that makes proofs for the
app's pages, mines the proof pool between them, grinds salts on spare cores, and can lend idle time to the help
desk and take one turn in the ceremony. The short version is in the [README](../README.md#prover).

| | |
|:---|:---|
| [What it reads](#what-it-reads) | the prover's API, log and two of its files, what it assumes about them, and the settings for a prover run as a system unit |
| [Pages](#pages) | the five pages and the header |
| [Settings](#settings) | where the prover is, how often it is asked, and the one setting that asks outside the machine |
| [What it does not show yet](#what-it-does-not-show-yet) | a proof of your own while it is made, points |

## What it reads

The prover's local API, its log, two files in its directory, and what the machine gives it. Nothing outside this
machine unless `pool_api` is set.

| SOURCE | WHAT | FOR |
|:---|:---|:---|
| `GET /health` | well or not, busy or not, how many of your own proofs wait, the program's key, what hashes leaves | the header and the Overview page |
| `GET /mine` | mining on or off, the address the points go to, the pool proof under way with its stage and what is left of it, proofs made this run, the salt grinding | the Mining page |
| `GET /helpdesk` | on or off, the desk, whether the model is here or how far its download has come, the question being answered | the Idle page |
| `GET /ceremony` | on or off, its state, why it is not contributing, the receipt once it has | the Idle page |
| the log (`journalctl`) | every line as a feed; each proof that ended and how; why the pool gave no work; the salt shares it counted | the Log page, the Proofs page, and the pool's proofs on the Mining page |
| `timing.json` | how long each stage of the last finished proof took | "a proof took" on the Overview page |
| `ceremony/log` | the last line the ceremony's tool wrote | "its tool said" on the Idle page |
| `unit_cmd` (`systemctl show`) | the unit's state, the memory it holds and has held at most, its processor time, how often it was started again | "the unit" on the Overview page |
| `/proc/meminfo` | the machine's memory: all of it, and what is still free to give | "memory" on the Overview page |
| `GET <pool_api>/prover/pool`, only where `pool_api` is set | how many proofs wait in the pool and how many are being made, and how many were proved today by how many provers | "the pool has" on the Mining page |

Three of those paths (`/mine`, `/helpdesk`, `/ceremony`) also take a `POST` that switches a job on or off, and
`/prove` takes one that starts a proof.
tacmon sends none of them: it only ever sends `GET`, so it can neither start a proof nor change a setting. Switch
mining, the help desk and the ceremony from the prover's own page (tacit.finance/prove).

The prover keeps a pool lease beside those two files (`pool-lease.json`), with a token in it. tacmon opens
`timing.json` and `ceremony/log` and no other path in that directory, and reads neither through a link.

**The proofs come from the log.** The prover keeps no list of what it has proved and its API gives none, so the
Proofs page and the Mining page's table of pool proofs are what the log says: from where the log command starts
reading (the last 2000 lines by default) and on for as long as tacmon runs, keeping the latest 500. A count marked
`(log)` is that; a count marked `this run` without it is the prover's own, since it last started.

### What it assumes

A prover installed with `tacit-prover install`, which on Linux makes a systemd **user** unit.

| ASSUMPTION | DEFAULT | SETTING |
|:---|:---|:---|
| Linux with systemd, the prover running as a user unit of yours | unit `tacit-prover`, read with `journalctl --user` | `prover.log_cmd` |
| its API on this machine | `http://127.0.0.1:47815` | `prover.url` |
| its directory, readable by you | `~/.tacit-prover` | `prover.data_dir` |

The log command asks for `-o short-unix`, which starts each line with the time it was written. A command that
writes bare lines works too: each is then shown without a time, and a proof in the tables without an age.

**The log's wording is an interface this monitor depends on.** The proofs, the shares counted and the pool's
reason for giving no work are read from the prover's log lines by how they begin. If a release of the prover
rewords one, nothing fails: the line still shows on the Log page, and it stops counting. A table that stays empty
while the Log page shows proofs ending is that.

Where there is no journal (macOS, where the prover runs under launchd), point `log_cmd` at a command that follows
the prover's output, for instance `["tail", "-n", "2000", "-F", "/path/to/its.log"]`. This has not been tried.

### A prover run as a system unit

A server that keeps every service under `/etc/systemd/system` can run the prover there too, as a unit with
`User=` set and `TACIT_PROVER_DIR` naming where it keeps its files ([`scripts/tacit-setup.sh`](tacit-setup.md) sets
one up this way on a fresh Debian 13 server):

```ini
[Service]
User=you
EnvironmentFile=/etc/tacit-prover/env
ExecStart=/usr/local/bin/tacit-prover serve
Restart=always
```

```sh
# /etc/tacit-prover/env
TACIT_MINE=0xYourAddress
TACIT_PROVER_DIR=/var/lib/tacit-prover
```

The three settings that follow the unit then drop `--user` and name that directory:

```toml
[prover]
enabled = true
data_dir = "/var/lib/tacit-prover"
log_cmd = ["journalctl", "-u", "tacit-prover", "-o", "short-unix", "-f", "-n", "2000"]
unit_cmd = ["systemctl", "show", "tacit-prover", "-p", "ActiveState", "-p", "MemoryCurrent", "-p", "MemoryPeak", "-p", "CPUUsageNSec", "-p", "NRestarts"]
```

Run tacmon as a user who may read the unit's journal (the unit's own user, or a member of `systemd-journal`)
and that directory.

## Pages

| KEY | PAGE | SHOWS |
|:---|:---|:---|
| `1` | Overview | whether it answers, what it is at now, how long a proof takes here, the memory it holds and the machine has left |
| `2` | Log | the prover's log as a feed; `w` for warnings only |
| `3` | Proofs | every proof the log reaches, newest first |
| `4` | Mining | the proof pool (on or off, the address, the job under way, what the pool last said) and the salt grinding (rate, threads, what counts as a share, what the pool counted), then the pool's proofs that ended |
| `5` | Idle | the help desk and the ceremony: switched on or off, what each is waiting for, and why not now |

The overview and the log are on `1` and `2`, as in the provider monitors. `--snapshot` still takes the first
page's old name, `status`. The rest are its own: those keep
Swaps on 3 and Market, Advisor, Maint and Tx on keys 5 to 8, and a prover has none of them.

### The header

Two rows. The first is the prover itself: whether it answers, what it is at **now**, and how many of your own
proofs wait behind that. The second is its side jobs: mining, pool proofs made this run, the salts, the help desk
and the ceremony, each in a word or two.

**Now** is one of:

| | |
|:---|:---|
| `pool job 7c41d09e  ●●●○ wrap · 4m06s in · about 1m11s left` | a pool proof, with the stage it is in of the four (core, shrink, wrap, groth16) and what is left by how long the stages took here last time |
| `a proof of your own` | busy, and the pool has no job here: a page on this machine asked for it |
| `a proof` | busy, and `/mine` does not answer, so whose it is cannot be told |
| `its turn in the ceremony` | the ceremony's tool is running |
| `a help desk question …` | the local model is answering one |
| `nothing: it is ready` | idle. The salts grind in this state, where they are on |
| `—` | the prover does not answer |

A figure the last read did not give is a dash, never a zero and never the figure from before: a prover that stops
answering is not drawn as still proving what it was. What the prover started with (its key, what hashes leaves)
stays, marked `as last read`.

### Overview

One pane that scrolls with `↑` and `↓`, in three sections. On a terminal wide enough for both, the first two
stand side by side.

**Prover** is the header's first row in full, then **a proof took**: the last finished proof's four stages and
their sum, from the prover's own record. That is this machine's speed, and what the "left" of a proof under way
is worked out from. **Jobs** is mining, the salts, the help desk and the ceremony, each in a few words.

**Machine** has two lines. **the unit** is the service manager's word: its state, the memory it holds now and
the most it has held, the processor time it has used, and how often it was started again. **memory** is what is
still free of all the machine has, in yellow under a tenth, and says so when the whole is under what the ceremony
asks for. Neither is kept
past a failed read: what a process held a while ago says nothing of now. On a machine without `/proc/meminfo` the
second is a dash.

Warnings are on the Log page, where `w` shows only them.

### Proofs

Each proof that ended, newest first: when, whose (`yours` or `pool`), its id, whether it was
proved, how long it took, and what came of it (the points the pool gave, or why it failed). A pool proof that was
made but not taken is `failed`, with the pool's reason.

### Mining

**Proof pool.** `the pool said` is the last reason the pool gave for leasing nothing, with its age, until it gives
work again or the prover restarts. The pool stops leasing to a prover for the day after several of its leases run
out or are handed back, and says so here.

Under both panes, **Pool proofs** lists the pool's proofs that ended, newest first, as the Proofs page does for
all of them; `↑↓` scrolls it.

`the pool has` is the pool's own count of all its work, where `pool_api` is set: proofs waiting and being made
now, and proofs made today by how many provers. It is why there is or is not a job to be had: an empty pool leases
nothing to anyone. Without the setting the line says it is not asked.

**Salt grinding.** `grinding` is `yes`, `off`, or `paused:` with the prover's reason (`proving`, `battery`,
`not mining`). `today` is the pool's own count for the address, under the names the pool gives its figures, and
is a dash until the pool has counted a share from this run today.

### Idle

**Help desk.** `the model` says whether it is installed, on its way (with how much of it is here), or not
installed and why: `it said` is the prover's own reason, such as there being no build of the model's runner for
this machine.

**Ceremony.** `not now` is the prover's reason for not contributing, which is often only that its tool failed.
`its tool said` is the last line of that tool's own log, which is where the real reason is: for instance that the
ceremony is not taking turns from the prover pool at the moment. Once the machine has contributed, the receipt's
place in the ceremony is shown and `its tool said` is not.

## Settings

| SETTING | DEFAULT | WHAT IT DOES |
|:---|:---|:---|
| `url` | `http://127.0.0.1:47815` | where the prover's API is. It is sent four `GET`s and nothing else |
| `data_dir` | `~/.tacit-prover` | the prover's directory (`TACIT_PROVER_DIR`), for `timing.json` and `ceremony/log`. A leading `~/` is your home directory |
| `log_cmd` | `journalctl --user -u tacit-prover -o short-unix -f -n 2000` | the command whose output is the prover's log. Started as a list of arguments, never through a shell |
| `unit_cmd` | `systemctl --user show tacit-prover -p ActiveState -p MemoryCurrent -p MemoryPeak -p CPUUsageNSec -p NRestarts` | the command that prints the unit's figures as `Key=Value` lines. Run every `refresh.files_secs`, held to 64 KiB and ten seconds. Empty: not run, and the Overview page has no line for the unit |
| `pool_api` | empty | the proof pool's API (`https://api.tacit.finance`). Turns on "the pool has" on the Mining page. Sends one `GET /prover/pool`, with no address and nothing else of yours in it; whoever answers learns that a prover is watched from your address on the network |
| `refresh.api_secs` | `2` | how often the four paths are read. Never more often than every second |
| `refresh.files_secs` | `10` | how often the files, the unit and the machine's memory are read |
| `refresh.pool_secs` | `60` | how often the pool is asked. Never more often than every 30 s |

Nothing leaves the machine unless `pool_api` is set or `url` names another machine.

## What it does not show yet

- **A proof of your own while it is made.** The prover gives a proof's stage only to who holds its id, and lists
  no ids. tacmon sees that the prover is busy with one, and its line in the log once it ends.
- **Points.** What the pool gave for a proof is in that proof's row. A total, and what the salts or the ceremony
  earned, are the pool's to say and are not read.
