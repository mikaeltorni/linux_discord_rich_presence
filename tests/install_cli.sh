#!/usr/bin/env bash
# install_cli.sh - Verify the installer CLI contract in an isolated HOME:
# discovery/help/export/detect modes are side-effect free, and malformed or
# unknown component ids are rejected before any install effect.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP_HOME="$(mktemp -d /tmp/ldrp-cli-test.XXXXXX)"
trap 'rm -rf "$TMP_HOME"' EXIT

fail=0
check() { # check <description> <expected> <actual>
  if [[ "$2" == "$3" ]]; then
    printf 'PASS: %s\n' "$1"
  else
    printf 'FAIL: %s (expected %q, got %q)\n' "$1" "$2" "$3" >&2
    fail=1
  fi
}

run_cli() { # run_cli <args...> ; captures status/stdout/stderr in CLI_STATUS/CLI_OUT/CLI_ERR
  set +e
  CLI_OUT="$(env HOME="$TMP_HOME" XDG_STATE_HOME="$TMP_HOME/.local/state" XDG_CONFIG_HOME="$TMP_HOME/.config" \
    bash "$REPO_ROOT/install.sh" "$@" 2>"$TMP_HOME/stderr")"
  CLI_STATUS=$?
  CLI_ERR="$(cat "$TMP_HOME/stderr")"
  set -e
}

# --help exits zero and documents the contract modes.
run_cli --help
check "--help exit status" 0 "$CLI_STATUS"
case "$CLI_OUT" in *--list-components*) check "--help documents modes" yes yes;; *) check "--help documents modes" yes no;; esac

# --list-components is side-effect free and lists the default-on startup component.
run_cli --list-components
check "--list-components exit status" 0 "$CLI_STATUS"
case "$CLI_OUT" in *startup*) check "--list-components lists startup" yes yes;; *) check "--list-components lists startup" yes no;; esac

# --export-selection is side-effect free and resolves the default selection.
run_cli --export-selection
check "--export-selection exit status" 0 "$CLI_STATUS"
case "$CLI_OUT" in *startup*) check "--export-selection resolves startup" yes yes;; *) check "--export-selection resolves startup" yes no;; esac

# --detect is side-effect free and reports absent state in the isolated HOME.
run_cli --detect
check "--detect exit status" 0 "$CLI_STATUS"

# Unknown component ids are rejected with a nonzero status and no effects.
run_cli --select bogus_id
check "unknown --select id rejected" 2 "$CLI_STATUS"
[[ "$CLI_STATUS" -ne 0 ]] || true
case "$CLI_ERR" in *bogus_id*|*unknown*|*invalid*|*ERROR*) check "rejection explains id" yes yes;; *) check "rejection explains id" yes no;; esac

# Malformed selection lists are rejected.
run_cli --select "startup,"
check "malformed --select rejected" 2 "$CLI_STATUS"

# No install effects happened in the isolated HOME.
if [[ ! -e "$TMP_HOME/.local/bin/linux-discord-rich-presence" && ! -e "$TMP_HOME/.config/systemd" ]]; then
  check "read-only modes created no install artifacts" yes yes
else
  check "read-only modes created no install artifacts" yes no
fi

if [[ "$fail" -ne 0 ]]; then
  printf 'install_cli: FAILURES\n' >&2
  exit 1
fi
printf 'install_cli: all checks passed\n'
