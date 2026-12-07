#!/usr/bin/env bash
# presence_setup.sh - Core install and component functions for
# linux_discord_rich_presence. Sourced by install.sh after the shared
# component framework is active and before installer/components.sh.

# msg - print a highlighted progress line when the framework has not defined one.
# Parameters: $* - message text. Returns: 0 always.
if ! declare -F msg >/dev/null 2>&1; then
  msg() { printf '\n==> %s\n' "$*"; }
fi

# ldrp_state_dir - resolve the ACC (Agent Command Center) tracker state dir.
# Parameters: none (uses ACC_TRACKER_STATE_DIR or the target user's state home).
# Returns: prints the state dir path; always 0.
ldrp_state_dir() {
  printf 'ldrp_state_dir parameters=none\n' >&2
  printf '%s\n' "${ACC_TRACKER_STATE_DIR:-$TARGET_HOME/.local/state/codex-agent-tracker}"
}

# ldrp_require_acc - enforce the ACC prerequisite before any dependent action.
# Reuses the installed ACC tracker state when present; when only a sibling
# linux_agent_command_center checkout exists, runs that owner's narrow agent_tracker
# component through its own installer, verifies the result, and only then
# proceeds. Stops when the required base cannot be produced.
# Parameters: none. Returns: 0 when the ACC state dir exists afterwards.
ldrp_require_acc() {
  printf 'ldrp_require_acc parameters=none\n' >&2
  local state_dir
  state_dir="$(ldrp_state_dir)"
  if [[ -d "$state_dir" ]]; then
    printf 'ldrp_require_acc return=0 (reusing %s)\n' "$state_dir" >&2
    return 0
  fi
  local acc_checkout="${AGENT_COMMAND_CENTER_DIR:-$SCRIPT_DIR/../linux_agent_command_center}"
  if [[ -z "${AGENT_COMMAND_CENTER_DIR:-}" && ! -f "$acc_checkout/install.sh" ]]; then
    acc_checkout="$SCRIPT_DIR/../agent_command_center"
  fi
  if [[ -f "$acc_checkout/install.sh" ]]; then
    msg "ACC tracker state missing; installing the agent_tracker base component via linux_agent_command_center"
    if ! bash "$acc_checkout/install.sh" --select agent_tracker; then
      printf 'ERROR: ACC base component agent_tracker failed; stopping dependent actions\n' >&2
      return 1
    fi
    state_dir="$(ldrp_state_dir)"
  fi
  if [[ ! -d "$state_dir" ]]; then
    printf 'ERROR: ACC (linux_agent_command_center) tracker state not found at %s\n' "$state_dir" >&2
    printf '       Install linux_agent_command_center first (its agent_tracker component), or set ACC_TRACKER_STATE_DIR.\n' >&2
    return 1
  fi
  printf 'ldrp_require_acc return=0\n' >&2
  return 0
}

# ldrp_install_core - build the Rust daemon and install the binary plus the
# systemd user unit. Always runs on install; idempotent.
# Parameters: none. Returns: 0 on success, nonzero on build/install failure.
ldrp_install_core() {
  printf 'ldrp_install_core parameters=none\n' >&2
  ldrp_require_acc || return 1
  local cargo_bin
  cargo_bin="$(command -v cargo || true)"
  if [[ -z "$cargo_bin" && -x "$TARGET_HOME/.cargo/bin/cargo" ]]; then
    cargo_bin="$TARGET_HOME/.cargo/bin/cargo"
  fi
  if [[ -z "$cargo_bin" ]]; then
    printf 'ERROR: cargo not found; install the Rust toolchain (rustup) first\n' >&2
    return 1
  fi
  msg "Building linux-discord-rich-presence (release)"
  (cd "$SCRIPT_DIR" && "$cargo_bin" build --release) || return 1
  msg "Installing binary and systemd user unit"
  install -D -m 755 "$SCRIPT_DIR/target/release/linux-discord-rich-presence" \
    "$TARGET_HOME/.local/bin/linux-discord-rich-presence"
  install -D -m 644 "$SCRIPT_DIR/systemd/linux-discord-rich-presence.service" \
    "$TARGET_HOME/.config/systemd/user/linux-discord-rich-presence.service"
  if command -v systemctl >/dev/null 2>&1 && [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
    systemctl --user daemon-reload || true
  fi
  printf 'ldrp_install_core return=0\n' >&2
  return 0
}

# configure_startup - default-on component: enable and start the presence
# daemon as a systemd user unit so it runs from login.
# Parameters: none. Returns: 0 when the unit is enabled and started.
configure_startup() {
  printf 'configure_startup parameters=none\n' >&2
  systemctl --user enable --now linux-discord-rich-presence.service
  local status=$?
  printf 'configure_startup return=%s\n' "$status" >&2
  return "$status"
}

# detect_startup - report whether the startup component is active.
# Parameters: none. Returns: 0 when the user unit is enabled, nonzero otherwise.
detect_startup() {
  printf 'detect_startup parameters=none\n' >&2
  systemctl --user is-enabled linux-discord-rich-presence.service >/dev/null 2>&1
}

# uninstall_startup - reverse the startup component: stop and disable the
# user unit (the installed binary and unit file stay in place for the core).
# Parameters: none. Returns: 0 always after best-effort disable.
uninstall_startup() {
  printf 'uninstall_startup parameters=none\n' >&2
  systemctl --user disable --now linux-discord-rich-presence.service >/dev/null 2>&1 || true
  return 0
}
