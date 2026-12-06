#!/usr/bin/env bash
#
# Brings the tacit checkout the providers run from up to date with origin/main, and restarts them. The checkout is the
# one the units name as their WorkingDirectory, not one beside this repo: pulling any other copy changes nothing they run.
#
#   bash scripts/update-tacit.sh              says what would change and asks before restarting
#   YES=1 bash scripts/update-tacit.sh        does not ask
#   make update-tacit
#
#   UNITS       the provider units (default: tacit-fastbridge-lp tacit-fastbridge-lp-btc; those not installed are skipped)
#   TACIT_DIR   the checkout to update (default: the units' WorkingDirectory)
#
# It stops before touching anything when the checkout has local changes, cannot fast-forward, or when a lock file under
# worker/ or worker-relay/ changes: those need `npm ci --omit=dev --ignore-scripts` there first, which it prints.
#
set -euo pipefail

UNITS="${UNITS:-tacit-fastbridge-lp tacit-fastbridge-lp-btc}"

die() { echo "update-tacit: $*" >&2; exit 1; }

units=()
for u in $UNITS; do
  [ "$(systemctl show "$u" -p LoadState --value 2>/dev/null)" = loaded ] && units+=("$u")
done
[ ${#units[@]} -gt 0 ] || die "none of these units is installed: $UNITS (set UNITS)"

dir="${TACIT_DIR:-}"
for u in "${units[@]}"; do
  wd=$(systemctl show "$u" -p WorkingDirectory --value)
  [ -n "$wd" ] || die "$u has no WorkingDirectory: set TACIT_DIR"
  if [ -z "$dir" ]; then dir=$wd
  elif [ "$(cd "$wd" && pwd -P)" != "$(cd "$dir" && pwd -P)" ]; then die "$u runs from $wd, not $dir: update one checkout at a time (set UNITS)"
  fi
done
dir=$(cd "$dir" && pwd -P)

# the checkout is usually root's: git then runs as its owner, and safe.directory lets it read a repo another user owns
owner=$(stat -c %U "$dir/.git") || die "$dir is not a git checkout"
gitcmd=(git -c safe.directory="$dir" -C "$dir")
# `command` keeps the function below from calling itself; sudo runs the binary, so it takes git as it is
if [ "$owner" = "$(id -un)" ]; then gitcmd=(command "${gitcmd[@]}"); else gitcmd=(sudo -u "$owner" "${gitcmd[@]}"); fi
git() { "${gitcmd[@]}" "$@"; }

changes=$(git status --porcelain --untracked-files=no) || die "git cannot read $dir as $owner"
[ -z "$changes" ] || die "$dir has local changes: commit or drop them first"

echo "checkout  $dir"
echo "units     ${units[*]}"
git fetch --quiet origin
old=$(git rev-parse HEAD)
new=$(git rev-parse origin/main)
if [ "$old" = "$new" ]; then
  echo "up to date at $(git log -1 --format='%h %cs' HEAD): nothing to do"
  exit 0
fi
git merge-base --is-ancestor "$old" "$new" || die "$(git rev-parse --short HEAD) is not behind origin/main: it cannot fast-forward"

echo "$(git log -1 --format='%h %cs' "$old") -> $(git log -1 --format='%h %cs' "$new"), $(git rev-list --count "$old..$new") commits"
locks=$(git diff --name-only "$old" "$new" -- worker/package-lock.json worker-relay/package-lock.json)
if [ -n "$locks" ]; then
  echo "these lock files change, so the packages need installing again before a restart:" >&2
  for l in $locks; do echo "  cd $dir/$(dirname "$l") && npm ci --omit=dev --ignore-scripts" >&2; done
  die "update the checkout by hand (git checkout --detach origin/main), install, then restart ${units[*]}"
fi

if [ -z "${YES:-}" ]; then
  [ -t 0 ] || die "no terminal to ask on: run with YES=1"
  read -r -p "update and restart ${units[*]}? [y/N] " answer
  [ "$answer" = y ] || [ "$answer" = Y ] || { echo "nothing changed"; exit 1; }
fi

# a checkout on a branch moves its branch; one on a detached HEAD (how a deploy is usually left) moves HEAD
if git symbolic-ref -q HEAD >/dev/null; then git merge --ff-only --quiet "$new"; else git checkout --quiet --detach "$new"; fi
since=$(date '+%Y-%m-%d %H:%M:%S')
sudo systemctl restart "${units[@]}"
echo "restarted at $since. A refused ad shows in the log as \"older provider\"; watch for it with:"
echo "  journalctl -u ${units[0]} --since '$since' -o cat | grep -i 'ad was'"
