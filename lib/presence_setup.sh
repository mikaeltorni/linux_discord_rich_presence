#!/usr/bin/env bash
# presence_setup.sh - Core install and component functions for
# linux_discord_rich_presence. Sourced by install.sh after the shared
# component framework is active and before installer/components.sh.

# msg - print a highlighted progress line when the framework has not defined one.
# Parameters: $* - message text. Returns: 0 always.
if ! declare -F msg >/dev/null 2>&1; then
  msg() { printf '\n==> %s\n' "$*"; }
fi

# Resolve the shared collector before installing the Discord daemon.
# Parameters: none; uses the target home and an optional checkout override.
# Returns: zero when the collector is executable, otherwise failure.
ldrp_require_counter() {
  printf 'ldrp_require_counter parameters=none\n' >&2
  local installed="$TARGET_HOME/.local/bin/linux_codex_token_counter.py"
  local checkout="${CODEX_TOKEN_COUNTER_DIR:-$SCRIPT_DIR/../linux_codex_token_counter_dep}"
  local status=0
  if [[ ! -x "$installed" ]]; then
    if [[ -z "${CODEX_TOKEN_COUNTER_DIR:-}" && ! -f "$checkout/install.sh" ]]; then
      checkout="$TARGET_HOME/projects/linux_codex_token_counter_dep"
    fi
    if { [[ -f "$checkout/install.sh" ]] || ensure_linked_repository \
      "Codex token counter" "$checkout" "https://github.com/mikaeltorni/linux_codex_token_counter_dep.git"; } &&
      bash "$checkout/install.sh" --select token_counter && [[ -x "$installed" ]]; then
      status=0
    else
      printf 'ERROR: Codex token counter dependency could not be installed\n' >&2
      status=1
    fi
  fi
  printf 'ldrp_require_counter return=%s\n' "$status" >&2
  return "$status"
}

# ldrp_env_var_notice - print a notice when an owned environment variable is
# already defined in the user's system, so the operator knows the daemon will
# pick that existing value up (or that the installer keeps it).
# Parameters: $1 - variable name. Returns: 0 always.
ldrp_env_var_notice() {
  local var="$1"
  local where="" value=""
  if [ -n "${!var+x}" ]; then
    where="current environment"; value="${!var}"
  else
    local rc_file
    for rc_file in "$TARGET_HOME/.bashrc" "$TARGET_HOME/.profile" "$TARGET_HOME/.zshrc" /etc/environment; do
      if [ -f "$rc_file" ] && grep -qsE "^[[:space:]]*(export[[:space:]]+)?${var}=" "$rc_file"; then
        where="$rc_file"
        value="$(grep -sE "^[[:space:]]*(export[[:space:]]+)?${var}=" "$rc_file" | tail -n1 | cut -d= -f2-)"
        value="${value//\"/}"; value="${value//\'/}"
        break
      fi
    done
    if [ -z "$where" ] && command -v systemctl >/dev/null 2>&1; then
      value="$(systemctl --user show-environment 2>/dev/null | sed -n "s/^${var}=//p" | tail -n1)"
      if [ -n "$value" ]; then
        where="systemctl --user show-environment"
      fi
    fi
  fi
  if [ -n "$where" ]; then
    printf 'Notice: %s already exists in %s (%s=%s) - the installer will keep it and the daemon will read this value\n' \
      "$var" "$where" "$var" "$value" >&2
  fi
  return 0
}

# ldrp_install_core - build the Rust daemon and install the binary plus the
# systemd user unit. Always runs on install; idempotent.
# Parameters: none. Returns: 0 on success, nonzero on build/install failure.
ldrp_install_core() {
  printf 'ldrp_install_core parameters=none\n' >&2
  ldrp_env_var_notice DRP_CLIENT_ID
  ldrp_env_var_notice DRP_CODEX_HOMES
  ldrp_require_counter || return 1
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
