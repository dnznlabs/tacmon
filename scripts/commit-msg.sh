#!/bin/bash
# Refuse a commit message that is not the org's form: ORG.md § Git Commits.
#
# Runs at the commit-msg stage, so it sees the final message file ($1) and can
# reject it before the commit exists — the only stage that can. A subject is
# cheap to fix now and permanent once pushed.
#
# What is NOT checked here: the body's content. "Never the diff, never the
# process" is a judgement, and a hook that guesses at it would refuse honest
# messages. The three mechanical rules are all this file claims.
set -euo pipefail

# pre-commit passes the message file as this hook's only argument at the
# commit-msg stage, which is why its `pass_filenames` is left at the default:
# with `pass_filenames: false` nothing is passed and every commit fails on an
# unbound $1. Measured 2026-11-29 against pre-commit in this project's devbox.
msg_file=${1:?commit-msg: no message file was passed; check pass_filenames in .pre-commit-config.yaml}
# The subject is the first line that is not a comment: git's own definition.
subject=$(grep -v '^#' "$msg_file" | sed '/./,$!d' | head -1)

# Git's own generated messages, and the forms that are rewritten later.
case $subject in
    Merge\ *|Revert\ *|fixup!\ *|squash!\ *|amend!\ *) exit 0 ;;
esac

types='feat|fix|refactor|docs|test|chore|perf|build|ci|style|revert'
fail() {
    echo "commit-msg: $1" >&2
    echo "commit-msg: subject was: ${subject}" >&2
    echo "commit-msg: the form is '<type>(<scope>): <what changed>' — ORG.md § Git Commits" >&2
    echo "commit-msg: types: ${types//|/, }" >&2
    exit 1
}

# An empty or comment-only message is git's own refusal to make, and its
# wording is better than this hook's.
[[ -n $subject ]] || exit 0
[[ $subject =~ ^($types)(\([^\)]+\))?!?:\ .+ ]] || fail "the subject has no conventional-commit type"
(( ${#subject} <= 72 )) || fail "the subject is ${#subject} characters; the limit is 72"

# `!` is a breaking change, and ORG.md requires the footer that says how to migrate.
if [[ $subject =~ ^($types)(\([^\)]+\))?!: ]] && ! grep -q '^BREAKING CHANGE:' "$msg_file"; then
    fail "'!' marks a breaking change, so the message needs a 'BREAKING CHANGE:' footer"
fi
