# Linux Discord Rich Presence instructions

This repository owns the `linux-discord-rich-presence` Rust daemon and its
installer integration. Keep the redacted presence implementation in this repo
rather than in `agent_command_center` or `linux_configuration_setup`.

- All programs here are Rust (the mt_stack language policy); Bash is only
  installer glue and tests for the shared installer framework.
- The addon depends on ACC (`agent_command_center`): read-only access to the
  ACC tracker state dir (`ACC_TRACKER_STATE_DIR` or
  `~/.local/state/codex-agent-tracker`). The installer must detect that
  prerequisite before acting and may bootstrap only the `agent_tracker` base
  component through the owning installer; never auto-install on discovery,
  detect, uninstall or export actions.
- Redaction contract: published Discord activity contains only aggregate
  24h stats. Never emit repository/project names or paths, agent kinds,
  model names, star data or credentials. `tests/presence_pipeline.rs` enforces
  this against fixture secrets.
- The `startup` component is default-on (systemd user unit enabled at login);
  keep the installer sudo-free in user mode and follow the selected Linux
  desktop deployment policy (no GUI reloads; `systemctl --user` only).
- Keep a standalone `install.sh` with the shared framework contract
  (`--list-components`, `--select`, `--default`, `--all`, `--detect`,
  `--reconfigure`, `--uninstall`, `--export-selection`) resolved from the
  licensed `.installer-support/` package; discovery/help/export stay
  side-effect free.
