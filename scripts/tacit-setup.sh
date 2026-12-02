#!/usr/bin/env bash
#
# Sets up Tacit's services on a fresh Debian 13 server, laid out the way tacmon's defaults expect: the prover, the
# fast bridge provider (TAC) and the Bitcoin-for-ETH provider, each a systemd unit of one service user. System level
# only: it needs nothing of tacmon's, and tacmon needs nothing of it.
#
#   sudo bash scripts/tacit-setup.sh              ask what is not answered yet, then make what is missing
#   sudo bash scripts/tacit-setup.sh --check      say what a run would change and change nothing (exit 1 if anything)
#   sudo bash scripts/tacit-setup.sh --yes        ask nothing: every default, and a new key where there is none
#   sudo bash scripts/tacit-setup.sh --no-start   set everything up and enable the units, but start none
#   sudo bash scripts/tacit-setup.sh --upgrade    also move the Tacit checkout to the newest TACIT_REF, Node.js to the
#                                                 newest LTS, and the prover to the release that checkout pins
#
# Run it again at any time: it only makes what is not there. It never replaces a key, an env file's line or a
# config.json, never changes the owner of a directory it finds, and refuses to run where a unit of the same name was
# written by something else. The units are its own: put a change to one in a drop-in (systemctl edit <unit>).
#
#   /opt/tacit                          the Tacit checkout (root's: the services cannot change their own code)
#   /opt/tacit-node/current             Node.js, checked against the release's SHASUMS256.txt
#   /usr/local/bin/tacit-prover         the prover release pinned in the checkout's dapp/prove.sh, sha256 checked
#   /etc/systemd/system/tacit-*.service the units
#   /etc/tacit-prover/env               the address the points go to, where the prover keeps its files
#   /etc/tacit-fastbridge-lp/           env (the key, root only) and config.json
#   /etc/tacit-fastbridge-lp-btc/env    the alert webhook and switches; its key is provider.key in its data directory
#   /var/lib/tacit-prover, /var/lib/tacit-fastbridge-lp, /var/lib/tacit-fastbridge-lp-btc    their data
#   /etc/tacit/setup.conf               the answers that are not secret, so a second run does not ask again
#
# A key is typed without echo or made here with openssl, written once, and never printed, logged or put on a command
# line. The Bitcoin-for-ETH provider is funded through Tacit's own setup (fastbridge-lp/setup.mjs), which this offers
# to start at the end and which can be run again until it is done.
#
# Environment, each in place of a question or a default:
#   TACIT_SERVICES   which to set up, comma separated: prover,fast-bridge,btc-eth
#   TACIT_OPERATOR   the login user who will run tacmon (joins the groups that read the records and the journal)
#   TACIT_MINE       the Ethereum address the prover's points go to
#   TACIT_HELPDESK   yes to lend the prover's idle time to the help desk (a 2.7 GB model, about 5 GB of memory)
#   TACIT_HELPDESK_API   the help desk it answers for
#   FB_LP_NAME, FB_LP_ALERT_WEBHOOK, FB_LP_AUTO_SHIELD (on or off)   the providers' name, alerts and auto-shield
#   TACIT_REPO, TACIT_REF   where the checkout comes from (https://github.com/src-company/tacit, main)
#   TACIT_USER       the service user (tacit)
#   NODE_VERSION     a Node.js version (v24.1.0) in place of the newest LTS
#
# SC2329 (SC2317 before shellcheck 0.11): the functions it calls unused are run through change(). SC1091: /etc/os-release is the machine's.
# shellcheck disable=SC2329,SC2317,SC1091
set -Eeuo pipefail
umask 022

TACIT_REPO=${TACIT_REPO:-https://github.com/src-company/tacit}
TACIT_REF=${TACIT_REF:-main}
TACIT_USER=${TACIT_USER:-tacit}
TACIT_HELPDESK_API=${TACIT_HELPDESK_API:-https://tacit-helpdesk.onrender.com}
PROVER_RELEASES=${TACIT_PROVER_BASE:-https://github.com/src-company/tacit/releases/download}
NODE_VERSION=${NODE_VERSION:-}
NODE_MIN=22

SRC=/opt/tacit
NODE_HOME=/opt/tacit-node
NODE=$NODE_HOME/current/bin/node
HOME_DIR=/var/lib/tacit
CONF=/etc/tacit/setup.conf
PROVER_BIN=/usr/local/bin/tacit-prover
PROVER_STAMP=/etc/tacit/prover.release
UNITS=/etc/systemd/system
MARK='# Written by tacit-setup.sh (tacmon). A change belongs in a drop-in: systemctl edit <this unit>'

PRV=tacit-prover
FB=tacit-fastbridge-lp
BTC=tacit-fastbridge-lp-btc

CHECK=0 YES=0 NO_START=0 UPGRADE=0 CHANGES=0 RELOAD=0
declare -A ANSWER=() RESTART=()
STARTED=()
NOTES=()

say() { printf '%s\n' "$*"; }
step() { printf '\n%s\n' "$*"; }
note() { NOTES+=("$*"); }
die() { printf 'tacit-setup: %s\n' "$*" >&2; exit 1; }
trap 'die "stopped at line $LINENO ($BASH_COMMAND). Nothing is lost: fix what it names and run this again."' ERR

# Every change goes through here, so --check and the count of what a run changed cannot disagree with what was done.
change() {
  local what=$1; shift
  CHANGES=$((CHANGES + 1))
  if ((CHECK)); then say "  would: $what"; return 0; fi
  say "  $what"
  "$@"
}

usage() { sed -n '3,12p' "$0" | sed 's/^# \{0,1\}//'; }

for arg in "$@"; do
  case $arg in
    --check) CHECK=1 ;;
    --yes) YES=1 ;;
    --no-start) NO_START=1 ;;
    --upgrade) UPGRADE=1 ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; die "unknown option $arg" ;;
  esac
done

INTERACTIVE=0
if [ -t 0 ] && ((!YES)) && ((!CHECK)); then INTERACTIVE=1; fi

want() { case ",${ANSWER[SERVICES]:-}," in *",$1,"*) return 0 ;; esac; return 1; }
have_systemd() { [ -d /run/systemd/system ]; }
env_has() { [ -f "$1" ] && grep -q "^$2=" "$1"; }
is_address() { [[ $1 =~ ^0x[0-9a-fA-F]{40}$ ]]; }
is_key() { [[ $1 =~ ^(0x)?[0-9a-fA-F]{64}$ ]]; }
is_webhook() { [[ $1 =~ ^https://[A-Za-z0-9._~:/?@!\&=+%,-]+$ ]]; }
is_name() { [[ $1 =~ ^[A-Za-z0-9\ ._-]{0,40}$ ]]; }

# ---- what the machine is

preflight() {
  [ "$(id -u)" = 0 ] || die "run it as root: sudo bash $0"
  local id='' ver=''
  if [ -r /etc/os-release ]; then id=$(. /etc/os-release && echo "${ID:-}"); ver=$(. /etc/os-release && echo "${VERSION_ID:-}"); fi
  if [ "$id $ver" != "debian 13" ] && [ -z "${TACIT_SETUP_FORCE:-}" ]; then
    die "this is written for Debian 13 and this is ${id:-unknown} ${ver:-}. TACIT_SETUP_FORCE=1 tries it anyway."
  fi
  case $(uname -m) in
    x86_64) NODE_ARCH=x64 PROVER_ARCH=x86_64 PIN_NAME=PIN_LINUX_X86_64 ;;
    aarch64) NODE_ARCH=arm64 PROVER_ARCH=aarch64 PIN_NAME=PIN_LINUX_AARCH64 ;;
    *) die "Tacit's prover has builds for x86-64 and arm64 only; this is $(uname -m)." ;;
  esac
  [[ $TACIT_USER =~ ^[a-z_][a-z0-9_-]{0,30}$ ]] || die "TACIT_USER is not a user name: $TACIT_USER"
  [[ $TACIT_REPO =~ ^https://[A-Za-z0-9._/-]+$ ]] || die "TACIT_REPO must be an https URL"
  [[ $TACIT_REF =~ ^[A-Za-z0-9._/-]+$ ]] || die "TACIT_REF is not a branch, tag or commit: $TACIT_REF"
  [[ $TACIT_HELPDESK_API =~ ^https://[A-Za-z0-9.-]+$ ]] || die "TACIT_HELPDESK_API must be https://<host>"
  # two runs at once would each see the key missing and each make one
  exec 9> /run/tacit-setup.lock
  flock -n 9 || die "another run of this script is under way"
  TMP=$(mktemp -d)
  trap 'rm -rf "$TMP"' EXIT
}

# A unit of the same name that this did not write is someone's working service: stop before anything is touched.
refuse_foreign_units() {
  local u f
  for u in "$@"; do
    f=$UNITS/$u.service
    if [ -e "$f" ] && [ "$(head -n 1 "$f")" != "$MARK" ]; then
      die "$f is already here and was not written by this script. This sets up a fresh server; it will not take over a service set up another way."
    fi
  done
}

# ---- the answers

load_conf() {
  local k v
  [ -f "$CONF" ] || return 0
  while IFS='=' read -r k v; do
    if [[ $k =~ ^[A-Z_]+$ ]] && [[ $v =~ ^[A-Za-z0-9,._-]*$ ]]; then ANSWER[$k]=$v; fi
  done < "$CONF"
}

save_conf() {
  local k text=''
  for k in SERVICES OPERATOR HELPDESK; do text+="$k=${ANSWER[$k]:-}"$'\n'; done
  # a here-string, not a pipe: a pipe would count the change in a subshell and lose it
  write_file "$CONF" root root 644 <<< "${text%$'\n'}" || true
}

# ask <question> <default>: the answer in REPLY. Nothing is asked with --yes, --check or no terminal.
ask() {
  REPLY=$2
  if ((!INTERACTIVE)); then return 0; fi
  local a
  read -r -p "$1 [$2] " a
  REPLY=${a:-$2}
}

ask_yes() {
  local d=$2
  while :; do
    ask "$1 (yes or no)" "$d"
    case ${REPLY,,} in y | yes) REPLY=yes; return 0 ;; n | no) REPLY=no; return 0 ;; esac
    say "  yes or no"
  done
}

# Typed without echo, and held to 64 hex digits before it is taken. An empty answer means: make one.
ask_key() {
  REPLY=
  if ((!INTERACTIVE)); then return 0; fi
  local a
  while :; do
    read -r -s -p "$1 " a; echo
    if [ -z "$a" ]; then return 0; fi
    if is_key "$a"; then a=${a#0x}; REPLY=${a,,}; return 0; fi
    say "  that is not a key (64 hex digits). Nothing was kept; try again, or press Enter to have one made."
  done
}

unasked() { if ((CHECK)); then CHANGES=$((CHANGES + 1)); say "  would ask: $1"; fi; }

questions() {
  local s list=''
  if [ -n "${TACIT_SERVICES:-}" ]; then ANSWER[SERVICES]=$TACIT_SERVICES; fi
  if [ -z "${ANSWER[SERVICES]:-}" ]; then
    unasked "which services to set up"
    for s in prover fast-bridge btc-eth; do
      case $s in
        prover) ask_yes "Set up the prover?" yes ;;
        fast-bridge) ask_yes "Set up the fast bridge provider (TAC)?" yes ;;
        btc-eth) ask_yes "Set up the Bitcoin-for-ETH provider?" yes ;;
      esac
      if [ "$REPLY" = yes ]; then list=${list:+$list,}$s; fi
    done
    [ -n "$list" ] || die "nothing to set up"
    ANSWER[SERVICES]=$list
  fi
  for s in ${ANSWER[SERVICES]//,/ }; do
    case $s in prover | fast-bridge | btc-eth) ;; *) die "no such service: $s (prover, fast-bridge, btc-eth)" ;; esac
  done

  if [ -n "${TACIT_OPERATOR+x}" ]; then ANSWER[OPERATOR]=$TACIT_OPERATOR; fi
  if [ -z "${ANSWER[OPERATOR]+x}" ]; then
    unasked "which login user will run tacmon"
    local d=${SUDO_USER:-}
    if [ "$d" = root ]; then d=; fi
    if ((INTERACTIVE)); then say "tacmon reads the services' records and journal: the login user who runs it joins the groups $TACIT_USER and systemd-journal."; fi
    ask "Which user is that? (none: run tacmon with sudo -u $TACIT_USER)" "${d:-none}"
    if [ "$REPLY" = none ]; then REPLY=; fi
    ANSWER[OPERATOR]=$REPLY
  fi
  if [ -n "${ANSWER[OPERATOR]}" ]; then
    getent passwd "${ANSWER[OPERATOR]}" > /dev/null || die "there is no user ${ANSWER[OPERATOR]} on this machine"
  fi

  if want prover; then
    if [ -n "${TACIT_HELPDESK:-}" ]; then ANSWER[HELPDESK]=$TACIT_HELPDESK; fi
    if [ -z "${ANSWER[HELPDESK]:-}" ]; then
      unasked "whether the prover answers for the help desk"
      ask_yes "Lend the prover's idle time to the help desk? (a 2.7 GB model and about 5 GB of memory)" no
      ANSWER[HELPDESK]=$REPLY
    fi
    case ${ANSWER[HELPDESK]} in yes | no) ;; *) die "TACIT_HELPDESK is yes or no" ;; esac
    if ! env_has "/etc/$PRV/env" TACIT_MINE; then
      MINE=${TACIT_MINE:-}
      if [ -z "$MINE" ]; then
        unasked "the address the prover's points go to"
        while :; do
          ask "The Ethereum address the prover's points go to (none: it proves and earns nothing)" none
          if [ "$REPLY" = none ]; then break; fi
          if is_address "$REPLY"; then MINE=$REPLY; break; fi
          say "  an address is 0x and 40 hex digits"
          if ((!INTERACTIVE)); then break; fi
        done
      fi
      if [ -n "$MINE" ] && ! is_address "$MINE"; then die "TACIT_MINE is not an address (0x and 40 hex digits)"; fi
    fi
  fi

  if want fast-bridge; then
    if [ ! -e "/etc/$FB/config.json" ]; then
      FB_NAME=${FB_LP_NAME:-}
      if [ -z "$FB_NAME" ]; then
        unasked "the fast bridge provider's name"
        ask "Name the fast bridge provider is listed under (none: Provider and six digits of its key)" none
        if [ "$REPLY" != none ]; then FB_NAME=$REPLY; fi
      fi
      is_name "$FB_NAME" || die "a provider's name is up to 40 letters, digits, spaces, dots, dashes and underscores"
    fi
    if ! env_has "/etc/$FB/env" FB_LP_KEY; then
      unasked "the fast bridge provider's key"
      ask_key "The fast bridge provider's key: paste one (it is not shown), or press Enter to have a new one made:"
      FB_KEY=$REPLY
    fi
  fi

  if want btc-eth; then
    if [ ! -e "/var/lib/$BTC/provider.key" ]; then
      # not counted by --check: left unanswered, nothing is written and Tacit's setup makes the key
      ask_key "The Bitcoin-for-ETH provider's key: paste one (it is not shown), or press Enter and Tacit's setup makes one:"
      BTC_KEY=$REPLY
    fi
    if ! env_has "/etc/$BTC/env" FB_LP_AUTO_SHIELD; then
      SHIELD=${FB_LP_AUTO_SHIELD:-}
      if [ -z "$SHIELD" ]; then
        unasked "whether the Bitcoin-for-ETH provider shields its own ETH"
        ask_yes "Should the Bitcoin-for-ETH provider shield the ETH sent to its pool account by itself?" yes
        if [ "$REPLY" = yes ]; then SHIELD=on; else SHIELD=off; fi
      fi
      case $SHIELD in on | off) ;; *) die "FB_LP_AUTO_SHIELD is on or off" ;; esac
    fi
  fi

  if { want fast-bridge && ! env_has "/etc/$FB/env" FB_LP_ALERT_WEBHOOK; } || { want btc-eth && ! env_has "/etc/$BTC/env" FB_LP_ALERT_WEBHOOK; }; then
    WEBHOOK=${FB_LP_ALERT_WEBHOOK:-}
    if [ -z "$WEBHOOK" ]; then
      unasked "the providers' alert webhook"
      while :; do
        ask "A Slack or Discord webhook for the providers' alerts (none: alerts go to the log only)" none
        if [ "$REPLY" = none ]; then break; fi
        if is_webhook "$REPLY"; then WEBHOOK=$REPLY; break; fi
        say "  a webhook is an https:// URL"
      done
    fi
    if [ -n "$WEBHOOK" ] && ! is_webhook "$WEBHOOK"; then die "FB_LP_ALERT_WEBHOOK is not an https:// URL"; fi
  fi
}

# ---- files

# put_file <from> <to> <owner> <group> <mode>: beside the target first, then renamed, so a run cut short leaves the old file or none
put_file() {
  install -o "$3" -g "$4" -m "$5" "$1" "$2.new"
  mv -f "$2.new" "$2"
}

put_text() { printf '%s\n' "$1" > "$TMP/text"; install -d -m 755 "$(dirname "$2")"; put_file "$TMP/text" "$2" "$3" "$4" "$5"; }

# write_file <path> <owner> <group> <mode>, the text on stdin: true when it wrote, false when the file was already that
write_file() {
  local text; text=$(cat)
  if [ -f "$1" ] && [ "$(cat "$1")" = "$text" ] && [ "$(stat -c '%U:%G %a' "$1")" = "$2:$3 $4" ]; then return 1; fi
  change "write $1" put_text "$text" "$1" "$2" "$3" "$4"
}

# A directory this finds under another owner is not this script's to take: it stops instead.
ensure_dir() {
  local p=$1 o=$2 g=$3 m=$4 have
  if [ ! -e "$p" ]; then change "make $p" install -d -o "$o" -g "$g" -m "$m" "$p"; return 0; fi
  [ -d "$p" ] || die "$p is there and is not a directory"
  have=$(stat -c '%U' "$p")
  [ "$have" = "$o" ] || die "$p belongs to $have, not $o: it was not made by this script, and is left as it is"
  if [ "$(stat -c '%G %a' "$p")" != "$g $m" ]; then change "set $p to $o:$g $m" install -d -o "$o" -g "$g" -m "$m" "$p"; fi
}

ensure_env_file() { if [ ! -e "$1" ]; then change "make $1" install -o root -g root -m "$2" /dev/null "$1"; fi; }

add_line() {
  if [ -s "$1" ] && [ -n "$(tail -c 1 "$1")" ]; then echo >> "$1"; fi
  printf '%s=%s\n' "$2" "$3" >> "$1"
}

# env_add <file> <key> <value>: only where the file has no such key, so an operator's edit is never undone. True when added.
env_add() {
  if env_has "$1" "$2"; then return 1; fi
  change "add $2 to $1" add_line "$1" "$2" "$3"
}

# ---- packages, the user, Node.js, the checkout

apt_install() {
  DEBIAN_FRONTEND=noninteractive apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq -o Dpkg::Use-Pty=0 --no-install-recommends "$@" > /dev/null
}

ensure_packages() {
  local p need=()
  for p in "$@"; do
    if [ "$(dpkg-query -W -f='${db:Status-Status}' "$p" 2> /dev/null || true)" != installed ]; then need+=("$p"); fi
  done
  if ((${#need[@]})); then change "install ${need[*]}" apt_install "${need[@]}"; fi
}

ensure_user() {
  if ! getent passwd "$TACIT_USER" > /dev/null; then
    change "make the service user $TACIT_USER" useradd --system --user-group --home-dir "$HOME_DIR" --shell /usr/sbin/nologin "$TACIT_USER"
  fi
  # its home holds what the prover downloads (the circuit, ~/.sp1)
  if getent passwd "$TACIT_USER" > /dev/null; then ensure_dir "$HOME_DIR" "$TACIT_USER" "$TACIT_USER" 750; else change "make $HOME_DIR" true; fi
}

in_group() { [[ " $(id -nG "$1") " == *" $2 "* ]]; }

ensure_operator() {
  local u=${ANSWER[OPERATOR]} g
  [ -n "$u" ] || return 0
  for g in "$TACIT_USER" systemd-journal; do
    if ! getent group "$g" > /dev/null; then
      if [ "$g" = "$TACIT_USER" ] && ((CHECK)); then change "add $u to the group $g" true; fi
      continue
    fi
    if ! in_group "$u" "$g"; then
      change "add $u to the group $g" usermod -aG "$g" "$u"
      note "$u was added to the group $g: log out and in again before running tacmon."
    fi
  done
}

# A download that stalls is given up after a minute rather than waited on for ever.
download() { curl -fsSL --retry 3 --connect-timeout 20 --speed-limit 1024 --speed-time 60 "$@"; }

node_major() { "$1" -p 'process.versions.node.split(".")[0]' 2> /dev/null || echo 0; }

install_node() {
  local v=$1 f sum
  f=node-$v-linux-$NODE_ARCH.tar.xz
  download -o "$TMP/$f" "https://nodejs.org/dist/$v/$f"
  download -o "$TMP/SHASUMS256.txt" "https://nodejs.org/dist/$v/SHASUMS256.txt"
  sum=$(awk -v f="$f" '$2 == f { print $1 }' "$TMP/SHASUMS256.txt")
  [[ $sum =~ ^[0-9a-f]{64}$ ]] || die "Node.js $v lists no checksum for $f"
  [ "$(sha256sum "$TMP/$f" | cut -d' ' -f1)" = "$sum" ] || die "the Node.js download does not match its checksum, so it was not installed"
  install -d -m 755 "$NODE_HOME"
  rm -rf "$NODE_HOME/.new" "${NODE_HOME:?}/$v"
  mkdir "$NODE_HOME/.new"
  tar -xJf "$TMP/$f" -C "$NODE_HOME/.new" --strip-components=1 --no-same-owner
  # run before it is the one the units name: a build this machine cannot start must not replace one it can
  "$NODE_HOME/.new/bin/node" --version > /dev/null || die "Node.js $v does not start on this machine, so it was not installed"
  mv "$NODE_HOME/.new" "$NODE_HOME/$v"
  ln -sfn "$v" "$NODE_HOME/current"
  rm -f "$TMP/$f"
}

ensure_node() {
  local v=$NODE_VERSION b major
  if [ -x "$NODE" ] && [ "$(node_major "$NODE")" -ge "$NODE_MIN" ] && ((!UPGRADE)) && [ -z "$v" ]; then
    :
  else
    if [ -z "$v" ]; then
      if command -v curl > /dev/null && command -v jq > /dev/null; then
        v=$(download https://nodejs.org/dist/index.json | jq -r '[.[] | select(.lts != false)][0].version')
      elif ((CHECK)); then
        v=newest-LTS
      fi
    fi
    if [ "$v" = newest-LTS ]; then
      change "install Node.js (the newest LTS) in $NODE_HOME" true
    else
      [[ $v =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "could not tell which Node.js to install (got \"$v\"): set NODE_VERSION"
      major=${v#v}
      [ "${major%%.*}" -ge "$NODE_MIN" ] || die "Tacit needs Node.js $NODE_MIN or newer; $v is older"
      if [ "$(readlink "$NODE_HOME/current" 2> /dev/null || true)" != "$v" ] || [ ! -x "$NODE" ]; then
        change "install Node.js $v in $NODE_HOME" install_node "$v"
        RESTART[$FB]=1 RESTART[$BTC]=1
      fi
    fi
  fi
  # on the PATH too, for Tacit's upkeep tools (tools/lp-run.sh runs `node`); a node that is already there stays
  for b in node npm npx; do
    if [ "$(readlink "/usr/local/bin/$b" 2> /dev/null || true)" = "$NODE_HOME/current/bin/$b" ]; then continue; fi
    if [ -e "/usr/local/bin/$b" ] || [ -L "/usr/local/bin/$b" ]; then
      note "/usr/local/bin/$b is not this script's and was left alone; the services use $NODE_HOME/current/bin."
      continue
    fi
    change "link /usr/local/bin/$b" ln -s "$NODE_HOME/current/bin/$b" "/usr/local/bin/$b"
  done
}

fetch_checkout() {
  install -d -m 755 "$SRC"
  git -C "$SRC" init -q
  # a run that was killed in the middle of a fetch leaves its lock, and git then refuses every later one; this run holds the only lock that counts
  find "$SRC/.git" -name '*.lock' -delete
  git -C "$SRC" remote remove origin 2> /dev/null || true
  git -C "$SRC" remote add origin "$TACIT_REPO"
  git -C "$SRC" -c http.lowSpeedLimit=1024 -c http.lowSpeedTime=60 fetch -q --depth 1 origin "$TACIT_REF"
  git -C "$SRC" -c advice.detachedHead=false checkout -q --detach FETCH_HEAD
}

checkout_head() { git -C "$SRC" rev-parse -q --verify HEAD 2> /dev/null || true; }

ensure_checkout() {
  local before
  if [ -e "$SRC" ] && [ ! -d "$SRC/.git" ]; then die "$SRC is there and is not a git checkout: it is left as it is"; fi
  before=$(checkout_head)
  if [ -n "$before" ] && [ -f "$SRC/fastbridge-lp/server.mjs" ]; then
    if ((!UPGRADE)); then return 0; fi
    if ((CHECK)); then say "  would look for a newer $TACIT_REF"; return 0; fi
    fetch_checkout
    if [ "$(checkout_head)" != "$before" ]; then
      CHANGES=$((CHANGES + 1))
      say "  moved $SRC from ${before:0:12} to $(checkout_head | cut -c1-12)"
      RESTART[$FB]=1 RESTART[$BTC]=1
    fi
    return 0
  fi
  change "fetch $TACIT_REPO ($TACIT_REF) into $SRC (a minute or two)" fetch_checkout
}

npm_ci() {
  # --ignore-scripts: no package's code runs as root. The cache is thrown away with the run, so nothing depends on whose HOME this is.
  PATH="$NODE_HOME/current/bin:$PATH" npm_config_cache="$TMP/npm" npm_config_update_notifier=false \
    npm ci --prefix "$SRC/$1" --omit=dev --ignore-scripts --no-audit --no-fund --loglevel=error
  printf '%s\n' "$2" > "$SRC/$1/node_modules/.tacit-setup"
}

# The lock file's sum is left in node_modules once npm has finished, so a run cut short, or a checkout moved on, installs again.
ensure_npm() {
  local d sum
  for d in worker-relay worker; do
    if [ ! -f "$SRC/$d/package-lock.json" ]; then
      if ((CHECK)); then change "install the packages of $d" true; continue; fi
      die "$SRC has no $d/package-lock.json: is $TACIT_REPO the Tacit repository?"
    fi
    sum=$(sha256sum "$SRC/$d/package-lock.json" | cut -d' ' -f1)
    if [ "$(cat "$SRC/$d/node_modules/.tacit-setup" 2> /dev/null || true)" = "$sum" ]; then continue; fi
    change "install the packages of $d" npm_ci "$d" "$sum"
    RESTART[$FB]=1 RESTART[$BTC]=1
  done
}

# ---- the prover

install_prover() {
  local tag=$1 sum=$2 f=tacit-prover-linux-$PROVER_ARCH.tar.gz
  download -o "$TMP/$f" "$PROVER_RELEASES/$tag/$f"
  [ "$(sha256sum "$TMP/$f" | cut -d' ' -f1)" = "$sum" ] || die "the prover download does not match the sha256 pinned in $SRC/dapp/prove.sh, so it was not installed"
  rm -rf "$TMP/prover"; mkdir "$TMP/prover"
  tar -xzf "$TMP/$f" -C "$TMP/prover" --no-same-owner
  [ -f "$TMP/prover/tacit-prover" ] || die "$f has no tacit-prover in it"
  put_file "$TMP/prover/tacit-prover" "$PROVER_BIN" root root 755
  put_text "$tag $sum" "$PROVER_STAMP" root root 644
  rm -rf "${TMP:?}/$f" "$TMP/prover"
}

setup_prover() {
  local tag='' sum='' env="/etc/$PRV/env"
  step "The prover"
  if [ -f "$SRC/dapp/prove.sh" ]; then
    tag=$(sed -n 's/^PIN_TAG=\(tacit-prover-v[0-9][0-9.]*\)$/\1/p' "$SRC/dapp/prove.sh" | head -n 1)
    sum=$(sed -n "s/^$PIN_NAME=\([0-9a-f]\{64\}\)\$/\1/p" "$SRC/dapp/prove.sh" | head -n 1)
    if [ -z "$tag" ] || [ -z "$sum" ]; then die "$SRC/dapp/prove.sh pins no prover release for this machine"; fi
    if [ ! -x "$PROVER_BIN" ] || [ "$(cat "$PROVER_STAMP" 2> /dev/null || true)" != "$tag $sum" ]; then
      change "install $tag as $PROVER_BIN" install_prover "$tag" "$sum"
      RESTART[$PRV]=1
    fi
  else
    change "install the prover release the checkout pins" true
  fi

  ensure_dir "/etc/$PRV" root root 755
  ensure_dir "/var/lib/$PRV" "$TACIT_USER" "$TACIT_USER" 750
  ensure_env_file "$env" 644
  if env_add "$env" TACIT_PROVER_DIR "/var/lib/$PRV"; then RESTART[$PRV]=1; fi
  # written even when empty: the line being there is how a later run knows the question was answered
  if env_add "$env" TACIT_MINE "${MINE:-}"; then RESTART[$PRV]=1; fi
  if [ "${ANSWER[HELPDESK]}" = yes ]; then
    if env_add "$env" TACIT_HELPDESK 1; then RESTART[$PRV]=1; fi
    if env_add "$env" TACIT_HELPDESK_API "$TACIT_HELPDESK_API"; then RESTART[$PRV]=1; fi
    # a server has no keyboard to be idle at and no battery to be off: without this the job never finds the machine free
    if env_add "$env" TACIT_HELPDESK_ALWAYS 1; then RESTART[$PRV]=1; fi
    if [ "$PROVER_ARCH" = x86_64 ]; then
      ensure_packages libgomp1
    else
      if env_add "$env" TACIT_HELPDESK_FETCH 0; then RESTART[$PRV]=1; fi
      note "The help desk is switched on, but Tacit publishes no llama-server for $PROVER_ARCH: build llama.cpp (the release $SRC/dapp/helpdesk-fetch.sh names) and put llama-server and model.gguf in /var/lib/$PRV/helpdesk/."
    fi
    if ! grep -q '^TACIT_MINE=0x' "$env" 2> /dev/null && [ -z "${MINE:-}" ]; then
      note "The help desk credits the address the prover mines for, and none is set: add TACIT_MINE=0x... to $env."
    fi
  fi

  if write_file "$UNITS/$PRV.service" root root 644 << EOF; then RELOAD=1 RESTART[$PRV]=1; fi
$MARK
[Unit]
Description=Tacit prover
Wants=network-online.target
After=network-online.target

[Service]
User=$TACIT_USER
Group=$TACIT_USER
WorkingDirectory=/var/lib/$PRV
# The address the points go to and where the prover keeps its files. The prover holds no key.
EnvironmentFile=/etc/$PRV/env
ExecStart=$PROVER_BIN serve
Restart=always
RestartSec=10
TimeoutStopSec=60
NoNewPrivileges=true
UMask=0027

[Install]
WantedBy=multi-user.target
EOF
}

# ---- the providers

provider_env() {
  local env=$1 unit=$2
  if env_add "$env" FB_LP_ALERT_WEBHOOK "${WEBHOOK:-}"; then RESTART[$unit]=1; fi
}

make_fb_config() {
  jq --arg dir "/var/lib/$FB" --arg name "${FB_NAME:-}" \
    '.dataDir = $dir | .port = 8787 | .trustProxy = false | del(.clientIp) | if $name == "" then . else .name = $name end' \
    "$SRC/fastbridge-lp/config.example.json" > "$TMP/config.json"
  put_file "$TMP/config.json" "/etc/$FB/config.json" root "$TACIT_USER" 640
}

# The key goes from the shell's own memory into the file: openssl writes to a pipe and printf is a builtin, so it is on no command line.
add_fb_key() {
  local key=${FB_KEY:-}
  if [ -z "$key" ]; then key=$(openssl rand -hex 32); FB_KEY_MADE=1; fi
  is_key "$key" || die "the key that was made is not 64 hex digits; nothing was written"
  add_line "/etc/$FB/env" FB_LP_KEY "$key"
}

setup_fast_bridge() {
  local env="/etc/$FB/env"
  step "The fast bridge provider"
  # the provider reads config.json as the service user; the env file is read by systemd, so only root needs it
  if getent group "$TACIT_USER" > /dev/null; then
    ensure_dir "/etc/$FB" root "$TACIT_USER" 750
    ensure_dir "/var/lib/$FB" "$TACIT_USER" "$TACIT_USER" 750
  else
    change "make /etc/$FB and /var/lib/$FB" true
  fi
  ensure_env_file "$env" 600
  if env_add "$env" FB_LP_CONFIG "/etc/$FB/config.json"; then RESTART[$FB]=1; fi
  provider_env "$env" "$FB"
  if ! env_has "$env" FB_LP_KEY; then
    change "write the provider's key to $env" add_fb_key
    RESTART[$FB]=1
  fi
  if [ ! -e "/etc/$FB/config.json" ]; then
    change "write /etc/$FB/config.json from Tacit's example" make_fb_config
    RESTART[$FB]=1
  fi

  if write_file "$UNITS/$FB.service" root root 644 << EOF; then RELOAD=1 RESTART[$FB]=1; fi
$MARK
[Unit]
Description=Tacit fast bridge liquidity provider
Wants=network-online.target
After=network-online.target

[Service]
User=$TACIT_USER
Group=$TACIT_USER
WorkingDirectory=$SRC
# The key, the alert webhook and where the config is. Every other setting belongs in the config.
EnvironmentFile=/etc/$FB/env
ExecStart=$NODE fastbridge-lp/server.mjs
Restart=always
RestartSec=10
TimeoutStopSec=60
NoNewPrivileges=true
UMask=0027

[Install]
WantedBy=multi-user.target
EOF
}

add_btc_key() {
  printf '%s\n' "$BTC_KEY" > "$TMP/provider.key"
  put_file "$TMP/provider.key" "/var/lib/$BTC/provider.key" "$TACIT_USER" "$TACIT_USER" 600
  rm -f "$TMP/provider.key"
}

setup_btc_eth() {
  local env="/etc/$BTC/env"
  step "The Bitcoin-for-ETH provider"
  ensure_dir "/etc/$BTC" root root 755
  if getent group "$TACIT_USER" > /dev/null; then
    ensure_dir "/var/lib/$BTC" "$TACIT_USER" "$TACIT_USER" 750
  else
    change "make /var/lib/$BTC" true
  fi
  ensure_env_file "$env" 600
  provider_env "$env" "$BTC"
  if env_add "$env" FB_LP_AUTO_SHIELD "${SHIELD:-off}"; then RESTART[$BTC]=1; fi
  if [ -n "${BTC_KEY:-}" ] && [ ! -e "/var/lib/$BTC/provider.key" ]; then
    change "write the provider's key to /var/lib/$BTC/provider.key" add_btc_key
  fi

  if write_file "$UNITS/$BTC.service" root root 644 << EOF; then RELOAD=1 RESTART[$BTC]=1; fi
$MARK
[Unit]
Description=Tacit fast bridge liquidity provider (BTC <-> ETH pair)
Wants=network-online.target
After=network-online.target
# Made by Tacit's own setup, which funds the provider first: $BTC_SETUP
ConditionPathExists=/var/lib/$BTC/config.json

[Service]
User=$TACIT_USER
Group=$TACIT_USER
WorkingDirectory=$SRC
# The alert webhook and switches only. The key is /var/lib/$BTC/provider.key: never set FB_LP_KEY here.
EnvironmentFile=/etc/$BTC/env
ExecStart=$NODE fastbridge-lp/setup.mjs run --data /var/lib/$BTC --port 8788
Restart=always
RestartSec=10
TimeoutStopSec=60
NoNewPrivileges=true
UMask=0027

[Install]
WantedBy=multi-user.target
EOF
}

BTC_SETUP="node fastbridge-lp/setup.mjs --data /var/lib/$BTC --port 8788 --no-start"
# the brackets keep pkill from matching the sudo that runs it; "--data" keeps it off the unit, which runs "setup.mjs run"
BTC_STOP='fastbridge-lp/setup[.]mjs --data'

# Tacit's setup as the service user, with nothing of root's environment: it would take a key from FB_LP_KEY if one were set.
# setpriv becomes the program it starts, so a signal for Tacit's setup reaches it and not a process in between.
run_btc_setup() {
  (cd "$SRC" && setpriv --reuid "$TACIT_USER" --regid "$TACIT_USER" --init-groups \
    env -i HOME="$HOME_DIR" PATH="$NODE_HOME/current/bin:/usr/bin:/bin" TERM="${TERM:-dumb}" \
    "$NODE" fastbridge-lp/setup.mjs --data "/var/lib/$BTC" --port 8788 --no-start)
}

fund_btc_eth() {
  [ -e "/var/lib/$BTC/config.json" ] && return 0
  ((CHECK)) && return 0
  if ((INTERACTIVE)); then
    step "Funding the Bitcoin-for-ETH provider"
    say "Tacit's own setup does this: it asks a name, fee and size, shows the two addresses to fund, waits for the ETH (three"
    say "hours at most), shields it and writes the config. It can be stopped and run again at any point, but once it has asked"
    say "its questions Ctrl-C no longer reaches it. To stop it, from another terminal:"
    say "  sudo pkill -INT -f '$BTC_STOP'"
    ask_yes "Run it now?" yes
    if [ "$REPLY" = yes ]; then run_btc_setup || true; fi
  fi
  if [ ! -e "/var/lib/$BTC/config.json" ]; then
    note "The Bitcoin-for-ETH provider is not funded yet, so its unit waits. Run this script again, or by hand: cd $SRC && sudo -u $TACIT_USER $BTC_SETUP ; then sudo systemctl start $BTC"
  fi
}

# ---- systemd

unit_up() {
  local u=$1
  if ! have_systemd; then return 0; fi
  if ! systemctl is-enabled -q "$u" 2> /dev/null; then change "enable $u" systemctl enable -q "$u"; fi
  if ((NO_START)); then return 0; fi
  if [ "$u" = "$BTC" ] && [ ! -e "/var/lib/$BTC/config.json" ]; then return 0; fi
  if systemctl is-active -q "$u"; then
    if [ -n "${RESTART[$u]:-}" ]; then change "restart $u (what it runs from changed)" systemctl restart "$u"; STARTED+=("$u"); fi
  else
    change "start $u" systemctl start "$u"
    STARTED+=("$u")
  fi
}

# A unit that starts and falls over is restarting, not active, a few seconds on.
settle() {
  local u bad=0
  if ((CHECK)) || ((${#STARTED[@]} == 0)); then return 0; fi
  sleep 8
  for u in "${STARTED[@]}"; do
    if ! systemctl is-active -q "$u"; then bad=1; note "$u did not stay up: journalctl -u $u -n 50 says why."; fi
  done
  return $bad
}

closing() {
  local n
  step "Done"
  if ((CHECK)); then
    case $CHANGES in 0) say "Nothing to change." ;; 1) say "1 thing would change." ;; *) say "$CHANGES things would change." ;; esac
    for n in "${NOTES[@]}"; do say "note: $n"; done
    return 0
  fi
  case $CHANGES in 0) say "Nothing needed changing." ;; 1) say "1 change made." ;; *) say "$CHANGES changes made." ;; esac
  if want fast-bridge; then
    if [ -n "${FB_KEY_MADE:-}" ]; then
      say ""
      say "BACK UP THE FAST BRIDGE PROVIDER'S KEY NOW. A new one was made and is in /etc/$FB/env, readable by root only."
      say "It is the provider's Bitcoin wallet and pool account: whoever has it has the funds, and nobody can recover it."
      say "  sudo grep '^FB_LP_KEY=' /etc/$FB/env      prints it: copy it somewhere offline"
    fi
    say ""
    say "The fast bridge provider says which addresses to fund when it starts:"
    say "  journalctl -u $FB -o cat | grep -m 1 poolAccount"
    say "Its fee, sizes and the reverse side are in /etc/$FB/config.json (sudo systemctl restart $FB after a change)."
  fi
  if want btc-eth && [ -e "/var/lib/$BTC/provider.key" ]; then
    say ""
    say "The Bitcoin-for-ETH provider's key is /var/lib/$BTC/provider.key. Back it up offline too:"
    say "  sudo cat /var/lib/$BTC/provider.key"
  fi
  if want prover && [ -f "/etc/$PRV/env" ]; then
    say ""
    say "The prover mines for the address in /etc/$PRV/env (TACIT_MINE). Its first proof downloads a 6.2 GB circuit."
  fi
  say ""
  say "For tacmon, in ~/.config/tacmon/config.toml of the user who runs it:"
  if want fast-bridge; then printf '\n  [fast_bridge]\n  enabled = true\n'; fi
  if want btc-eth; then printf '\n  [btc_eth]\n  enabled = true\n'; fi
  if want prover; then
    printf '\n  [prover]\n  enabled = true\n  data_dir = "/var/lib/%s"\n' "$PRV"
    printf '  log_cmd = ["journalctl", "-u", "%s", "-o", "short-unix", "-f", "-n", "2000"]\n' "$PRV"
    printf '  unit_cmd = ["systemctl", "show", "%s", "-p", "ActiveState", "-p", "MemoryCurrent", "-p", "MemoryPeak", "-p", "CPUUsageNSec", "-p", "NRestarts"]\n' "$PRV"
  fi
  if want fast-bridge; then
    say ""
    say "tacmon's helper for the provider's upkeep tools finds the checkout with TACIT_DIR=$SRC (scripts/helpers/fast-bridge)."
  fi
  if want fast-bridge || want btc-eth; then
    say "Back up the swap records, the one thing a provider cannot lose: scripts/backup-swaps.sh."
  fi
  if ((${#NOTES[@]})); then
    say ""
    for n in "${NOTES[@]}"; do say "note: $n"; done
  fi
}

# ---- the run

preflight
load_conf
questions
units=()
if want prover; then units+=("$PRV"); fi
if want fast-bridge; then units+=("$FB"); fi
if want btc-eth; then units+=("$BTC"); fi
refuse_foreign_units "${units[@]}"

step "The machine"
# libatomic1: Node.js's own builds link it, and a minimal Debian has none
ensure_packages ca-certificates curl git jq libatomic1 openssl xz-utils
save_conf
ensure_user
ensure_operator
if want fast-bridge || want btc-eth; then ensure_node; fi
ensure_checkout
if want fast-bridge || want btc-eth; then ensure_npm; fi

if want prover; then setup_prover; fi
if want fast-bridge; then setup_fast_bridge; fi
if want btc-eth; then setup_btc_eth; fi

step "The units"
if have_systemd; then
  if ((RELOAD)) && ((!CHECK)); then systemctl daemon-reload; fi
else
  note "systemd is not running here, so the units were written and nothing was enabled or started."
fi
for u in "${units[@]}"; do unit_up "$u"; done
if want btc-eth; then
  fund_btc_eth
  unit_up "$BTC"
fi

failed=0
settle || failed=1
closing
if ((CHECK)) && ((CHANGES)); then exit 1; fi
exit $failed
