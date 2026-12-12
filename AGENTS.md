# Linux Discord Rich Presence instructions

This repository owns the `linux-discord-rich-presence` Rust daemon and its
installer integration. Keep the redacted presence implementation in this repo
rather than in `linux_agent_command_center` or `linux_configuration_setup`.

- All programs here are Rust (the mt_stack language policy); Bash is only
  installer glue and tests for the shared installer framework.
- Use the independent `linux_codex_token_counter_dep` executable for processed
  Codex totals. Detect the executable before invoking the owner installer for
  its `token_counter` component. Keep discovery and removal free of auto-installs.
- ACC statistics are optional and read automatically from the standard state
  directory when available. `--state-dir` and `ACC_TRACKER_STATE_DIR` override
  that directory. The daemon must be usable without an ACC checkout,
  installation, tracker state directory, or service.
- Publish aggregate counts only. Keep project names and paths, agent
  identities and kinds, star data, and credentials out of the Discord payload.
  Verify redaction with the CLI and IPC fixture checks.
- The `startup` component is default-on (systemd user unit enabled at login);
  keep the installer sudo-free in user mode and follow the selected Linux
  desktop deployment policy (no GUI reloads; `systemctl --user` only).
- Keep a standalone `install.sh` with the shared framework contract
  (`--list-components`, `--select`, `--default`, `--all`, `--detect`,
  `--reconfigure`, `--uninstall`, `--export-selection`) resolved from the
  licensed `.installer-support/` package; discovery/help/export stay
  side-effect free.
- The Discord application client id is a secret: `setup <CLIENT_ID>` writes it
  only to `~/.config/linux-discord-rich-presence/client_id` (0600) — never
  into this repo. Never commit it; `.gitignore` lists `client_id` and
  `tests/no_secrets_in_repo.rs` fails the suite if a 15+ digit run appears in
  tracked sources (only known synthetic test ids are allowed).
