# Setting up a server

`scripts/tacit-setup.sh` sets up Tacit's services on a fresh Debian 13 server, laid out the way `tacmon`'s defaults
expect: the prover, the fast bridge provider (TAC) and the Bitcoin-for-ETH provider, each a systemd unit under
`/etc/systemd/system`, all run by one service user. It is one way to run them, not the only one, and nothing in it is
part of Tacit.

It works at the system level, with `apt` and `systemd`. It needs nothing of `tacmon`'s (not its devbox, not its
binary), and `tacmon` needs nothing of it: the script is one file, and can be copied to the server by itself.

```bash
sudo bash scripts/tacit-setup.sh              # ask what is not answered yet, then make what is missing
sudo bash scripts/tacit-setup.sh --check      # say what a run would change and change nothing (exit 1 if anything)
sudo bash scripts/tacit-setup.sh --yes        # ask nothing: every default, and a new key where there is none
sudo bash scripts/tacit-setup.sh --no-start   # set everything up and enable the units, but start none
sudo bash scripts/tacit-setup.sh --upgrade    # also move the checkout, Node.js and the prover to their newest
```

| | |
|:---|:---|
| [What it makes](#what-it-makes) | the user, the directories, the units |
| [What it asks](#what-it-asks) | the questions, and the variable that answers each without a terminal |
| [Running it again](#running-it-again) | what a second run does, and what it never touches |
| [The keys](#the-keys) | where each provider's key is, and backing it up |
| [After it](#after-it) | funding the providers, and pointing tacmon at them |
| [Upgrading](#upgrading) | a newer Tacit, Node.js or prover |

## What it makes

| PATH | WHAT | OWNER, MODE |
|:---|:---|:---|
| `/opt/tacit` | the Tacit checkout, at `TACIT_REF` of `TACIT_REPO` | `root`, so a service cannot change the code it runs |
| `/opt/tacit-node/current` | Node.js, the newest LTS, checked against the release's `SHASUMS256.txt` | `root` |
| `/usr/local/bin/tacit-prover` | the prover release pinned in the checkout's `dapp/prove.sh`, its sha256 checked | `root` |
| `/etc/systemd/system/tacit-prover.service`, `tacit-fastbridge-lp.service`, `tacit-fastbridge-lp-btc.service` | the units | `root` |
| `/etc/tacit-prover/env` | the address the points go to, where the prover keeps its files | `root`, 644 |
| `/etc/tacit-fastbridge-lp/env` | the provider's key, the alert webhook, where the config is | `root`, 600 |
| `/etc/tacit-fastbridge-lp/config.json` | Tacit's `config.example.json` with the data directory set | `root:tacit`, 640 |
| `/etc/tacit-fastbridge-lp-btc/env` | the alert webhook and the auto-shield switch | `root`, 600 |
| `/var/lib/tacit-prover`, `/var/lib/tacit-fastbridge-lp`, `/var/lib/tacit-fastbridge-lp-btc` | each service's data | `tacit:tacit`, 750 |
| `/var/lib/tacit` | the service user's home: the prover's 6.2 GB circuit goes here | `tacit:tacit`, 750 |
| `/etc/tacit/setup.conf` | the answers that are not secret | `root`, 644 |

The service user is `tacit` (`TACIT_USER` names another): a system user with no shell and no password. `node`,
`npm` and `npx` are also linked into `/usr/local/bin` where nothing of that name is there, because Tacit's upkeep
tools run `node` from the `PATH`.

The fast bridge provider's config is Tacit's example with three changes: `dataDir` is `/var/lib/tacit-fastbridge-lp`,
`trustProxy` is off and `clientIp` is removed, since nothing stands in front of the provider here. Put it behind a
proxy and Tacit's README says what `clientIp` must then be. Fees, sizes and the reverse side are as Tacit ships them:
yours to set in that file.

The units carry no hardening beyond `NoNewPrivileges` and a umask that keeps the data from other users. A provider
holds funds, and a sandbox setting that has not been run through a whole swap is a way to lose one.

Packages installed with `apt`, where missing: `ca-certificates`, `curl`, `git`, `jq`, `libatomic1`, `openssl`,
`xz-utils`, and `libgomp1` with the help desk on x86-64.

## What it asks

Everything is asked first, before anything is changed, so the rest runs unattended. With `--yes`, or with no
terminal, nothing is asked and each default applies.

| QUESTION | DEFAULT | VARIABLE |
|:---|:---|:---|
| which of the three services to set up | all | `TACIT_SERVICES=prover,fast-bridge,btc-eth` |
| the login user who will run `tacmon` | whoever ran `sudo`, or none | `TACIT_OPERATOR` |
| the Ethereum address the prover's points go to | none: it proves and earns nothing | `TACIT_MINE` |
| whether the prover lends its idle time to the help desk | no | `TACIT_HELPDESK=yes` |
| the fast bridge provider's name | none | `FB_LP_NAME` |
| the fast bridge provider's key | a new one is made | (typed only) |
| the Bitcoin-for-ETH provider's key | Tacit's setup makes one | (typed only) |
| whether the Bitcoin-for-ETH provider shields the ETH sent to it by itself | yes | `FB_LP_AUTO_SHIELD=on` |
| a Slack or Discord webhook for the providers' alerts | none | `FB_LP_ALERT_WEBHOOK` |

**The operator.** `tacmon` reads the services' records and their journal. The user named joins the groups `tacit`
and `systemd-journal`, which is what those two reads take; a new group counts from the next login. With none,
run `tacmon` as the service user: `sudo -u tacit tacmon`.

**The help desk** is off unless asked for: a 2.7 GB model and about 5 GB of memory while it answers. On x86-64 the
prover downloads the model and `llama-server` itself, each checked against a sha256 it carries. Tacit publishes no
`llama-server` for arm64, so there the script switches the job on, tells the prover not to try the download, and says
which two files to build and put in `/var/lib/tacit-prover/helpdesk/`.

## Running it again

Run it as often as you like. Each step looks at what is there and makes only what is missing, so a run that was
interrupted (a dropped connection, Ctrl-C, a reboot) is finished by running it again. `--check` lists what a run
would do; on a server that is set up it says `Nothing to change.` and exits 0.

What it never does:

- **Replace a key.** A key that is there is never read back, changed or made again.
- **Change a line of an env file or a `config.json`.** It adds a line an env file lacks and leaves the rest, so an
  edit of yours stays. To change the address the prover mines for, edit `/etc/tacit-prover/env` and restart the unit.
- **Take a directory it did not make.** One it finds under another owner stops the run.
- **Take over a service.** A unit of the same name that it did not write stops the run before anything is touched:
  it sets up a fresh server, and will not adopt a provider set up another way.
- **Move the code under a running provider.** The checkout, Node.js and the prover stay where the first run put
  them until `--upgrade`.

The unit files are the script's own and are written again when they differ. Put a change of yours in a drop-in
(`sudo systemctl edit tacit-prover`), which it does not touch. A unit whose files changed is restarted; one that did
not is left running.

## The keys

A key is the provider: its Bitcoin wallet, its pool account and its swap secrets. Whoever has it has the funds, and
nobody can recover a lost one.

| PROVIDER | WHERE THE KEY IS | TO BACK IT UP |
|:---|:---|:---|
| fast bridge (TAC) | `FB_LP_KEY` in `/etc/tacit-fastbridge-lp/env`, readable by `root` only | `sudo grep '^FB_LP_KEY=' /etc/tacit-fastbridge-lp/env` |
| Bitcoin-for-ETH | `/var/lib/tacit-fastbridge-lp-btc/provider.key`, readable by the service user only | `sudo cat /var/lib/tacit-fastbridge-lp-btc/provider.key` |

They are in two places because Tacit reads them in two ways: the TAC provider takes its key from the environment
only, and Tacit's setup for the pair keeps one in a file.

The script takes a key typed at its prompt, without echo, or makes one with `openssl rand`. Either is held to 64 hex
digits, written once, and never printed, logged or put on a command line. It does not print a key it made: it says
where the key is and the command that shows it. **Copy it somewhere offline before you fund the provider.**

## After it

**The fast bridge provider** starts at once and names its addresses in its first log line:

```bash
journalctl -u tacit-fastbridge-lp -o cat | grep -m 1 poolAccount
```

Send TAC and a little ETH for gas to `poolAccount`, as Tacit's
[Run one that stays on](https://github.com/src-company/tacit/blob/main/fastbridge-lp/README.md#run-one-that-stays-on)
describes from its step 1.

**The Bitcoin-for-ETH provider** is funded through Tacit's own
[setup](https://github.com/src-company/tacit/blob/main/fastbridge-lp/README.md#quick-start-a-bitcoin-for-eth-provider),
which asks a name, fee and size, shows the two addresses, waits for the ETH, shields it and writes the config. The
script offers to start it at the end of a run at a terminal, and starts the unit when it is done. It can be stopped
and run again at any point, by running the script again or by hand:

```bash
cd /opt/tacit && sudo -u tacit node fastbridge-lp/setup.mjs --data /var/lib/tacit-fastbridge-lp-btc --port 8788 --no-start
sudo systemctl start tacit-fastbridge-lp-btc
```

Until that config exists the unit is enabled and waits (`ConditionPathExists`).

**Ctrl-C does not stop Tacit's setup once it has asked its questions.** Its prompts keep the terminal, so the key
press never becomes a signal. It waits three hours for the ETH at most; to stop it sooner, from another terminal:

```bash
sudo pkill -INT -f 'fastbridge-lp/setup[.]mjs --data'
```

It then says it stopped and that nothing is lost, and the script carries on to its end.

**tacmon.** The providers' defaults already match this layout. The prover's assume a user unit, so it takes three
settings more, which the script prints at the end and [the prover's guide](prover.md#a-prover-run-as-a-system-unit)
explains:

```toml
[fast_bridge]
enabled = true

[btc_eth]
enabled = true

[prover]
enabled = true
data_dir = "/var/lib/tacit-prover"
log_cmd = ["journalctl", "-u", "tacit-prover", "-o", "short-unix", "-f", "-n", "2000"]
unit_cmd = ["systemctl", "show", "tacit-prover", "-p", "ActiveState", "-p", "MemoryCurrent", "-p", "MemoryPeak", "-p", "CPUUsageNSec", "-p", "NRestarts"]
```

`scripts/helpers/fast-bridge` finds the checkout with `TACIT_DIR=/opt/tacit`, and reads the key through `sudo`.

**Back up the swap records**, the one piece of state a provider cannot lose: `scripts/backup-swaps.sh`.

## Upgrading

```bash
sudo bash scripts/tacit-setup.sh --upgrade
```

moves the checkout to the newest commit of `TACIT_REF`, installs the packages a changed lock file asks for, moves
Node.js to the newest LTS, installs the prover release the new checkout pins, and restarts the units whose files
changed. A provider reads its swap records back and goes on from the stored step, so a restart is safe; Tacit's
README says how to stop one for good.

`TACIT_REF` takes a branch, a tag or a commit, and `NODE_VERSION` a version in place of the newest LTS, for a server
that must not move by itself.

## What has been run, and what has not

Written for Debian 13 on x86-64 and arm64, and refuses to start elsewhere (`TACIT_SETUP_FORCE=1` tries anyway).
`.github/workflows/setup.yml` runs it twice in a clean Debian 13 container on every change to it, and fails if the
second run finds anything to do. A container has no systemd, so what that proves is everything up to the units being
written; enabling and starting them is not run there.
