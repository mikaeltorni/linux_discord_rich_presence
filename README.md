# Linux Discord Rich Presence — coding-agent activity for Discord

[![Last commit](https://img.shields.io/github/last-commit/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/commits/master)
[![Commit activity](https://img.shields.io/github/commit-activity/m/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/graphs/commit-activity)
[![Issues](https://img.shields.io/github/issues/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/issues)

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

## Repository dependency

The daemon uses the [Linux Codex Token Counter Dependency](https://github.com/mikaeltorni/linux_codex_token_counter_dep)
to read local Codex usage and count project commits with Git. The installer
reuses the installed collector.
On a clean install it runs only the dependency's `token_counter` component
and verifies the result before building the daemon. A sibling checkout, a
checkout in `~/projects`, or a path set in `CODEX_TOKEN_COUNTER_DIR` works
offline. Discovery and removal do not install dependencies.

Linux Discord Rich Presence is a Rust daemon that shows processed tokens
over the trailing 24 hours via local Discord IPC. With zero tokens in the
window, the standalone mode clears the activity.

```text
42K tokens
```

In standalone mode the Codex collector queries `~/.codex` and numbered `~/.codex-account-N`
homes. Set `CODEX_HOME` to select one home or `DRP_CODEX_HOMES` to
select one or more homes using colon-separated absolute paths.
`DRP_CODEX_HOMES` takes precedence. Each home contains a `sessions/`
directory.

```bash
DRP_CODEX_HOMES="$HOME/.codex:$HOME/.codex-account-2" linux-discord-rich-presence --dry-run
```

For the systemd user service, set `Environment=DRP_CODEX_HOMES=...`
in a `[Service]` drop-in using
`systemctl --user edit linux-discord-rich-presence.service`. Restart the
service to apply it.

### Optional ACC activity

When tracker files are available, the card shows the running-agent count
first, followed by commits, tokens, total runtime and favourite model.

```text
1 running | 5 commits | 42K tokens | 50m total runtime | GPT-6.2 Sol as favourite model
```

The favourite model is displayed without any free-tier word: a `free` marker
on the model name (`:free` or `-free` suffix, standalone word, or `(free)`
label) is stripped before the name reaches the card.

The daemon uses ACC's combined token count across all harnesses, including
Vibe, Codex and Antigravity. It reads `daily_token_usage.json` first, then
the daily token totals in `daily_activity.json`. Only when both totals are
missing or zero does it query the standalone Codex collector. Setting
`DRP_CODEX_HOMES` affects that fallback.

Like the ACC dashboard heading, this count sums both UTC calendar dates
touched by the last 24 hours. It can exceed the total in a single day's
tooltip. Standalone mode uses the collector's rolling 24-hour window.

The daemon checks the full session list in `agent_status_snapshot.json`,
including sessions without a linked note. Older snapshots can supply the
note index or the status bar's running count instead.
A `RUNNING` agent counts as soon as ACC reports `active_turn` or `run_active`
as true, even while the dashboard says "Awaiting plan" or "Estimating time".
A valid remaining-time estimate also counts for a `RUNNING` row without
active flags. Queued and finished agents stay out of the count.

The daemon looks in
`${XDG_STATE_HOME:-$HOME/.local/state}/codex-agent-tracker` by default.
Use `--state-dir DIR` or `ACC_TRACKER_STATE_DIR` to select another
location. With no tracker data, the daemon uses the Codex collector alone.

ACC mode clears the card when the tracker reports zero running agents.
Use `linux-discord-rich-presence --dry-run` to check the count locally.
Discord uses the same `commits_24h` value as the AFK heading in
`daily_activity.json`. ACC refreshes it about every five minutes using
the shared dependency. If the value is missing or more than six minutes old,
Discord queries the dependency directly using the snapshot's `commit_roots`
or, on older trackers, the project map.

The collector counts unique Git commits in the trailing 86,400 seconds.
It checks all local branches, including unpushed work, and the current
HEAD for commits authored or committed by the configured Git email and
uses the committer timestamp. Merges count. Automatic notes syncs stay
out unless the notes repository is a tracked project. The count covers
project work by that identity, including work outside agent sessions.

If neither the rolling snapshot nor direct Git query is available, the
daemon estimates commits from daily totals.
To upgrade an older collector, run `bash install.sh --select token_counter`
in the dependency checkout. Runtime uses AFK tracker or sampled agent
seconds. Both daily estimates prorate a partially included previous day.
Project and repository names and paths, agent identities, star data, and
credentials stay out of the presence payload.

## Quickstart

Clone the project and see which installer components are available:

```bash
git clone --depth 1 https://github.com/mikaeltorni/linux_discord_rich_presence.git
cd linux_discord_rich_presence
bash install.sh --list-components
```

## Installation

```bash
bash install.sh --help              # show installer usage
bash install.sh --list-components   # inspect components (side-effect free)
bash install.sh --default           # core + default-on components (startup enabled)
bash install.sh --select startup    # core + only the startup component
bash install.sh --all               # core + every component
bash install.sh --detect            # installed-state report (side-effect free)
bash install.sh --reconfigure startup
bash install.sh --uninstall startup
bash install.sh --export-selection  # resolved selection JSON (side-effect free)
```

Run `bash install.sh` for the component menu in a terminal or the default selection in unattended mode. The installer builds the Rust binary, installs it to `~/.local/bin/linux-discord-rich-presence`, and installs the systemd user unit. The default `startup` component enables and starts the service. Run the installer and setup as your desktop user. The installer also supports being called by the parent installer under sudo and re-executes as the target desktop user.

### Set up Discord and test

In the Discord Developer Portal, create an application and copy its Application ID. To show the reporting window in the card title, include it in the application name (for example, **Agent Activity · Past 24 Hours**). Upload a Rich Presence image with the asset key `logo` to replace the default app image. Open Discord desktop and enable **Share your activity** in its Activity Privacy settings. [Discord Developer Portal](https://discord.com/developers/applications)

```bash
read -r -s -p 'Discord Application ID: ' discord_app_id
printf '\n'
linux-discord-rich-presence setup "$discord_app_id" --test
unset discord_app_id
```

`setup CLIENT_ID` validates the 17–20 digit ID and atomically saves it with mode `0600` under `${XDG_CONFIG_HOME:-$HOME/.config}/linux-discord-rich-presence/client_id`. It enables and starts the systemd user service and enables lingering so the user manager runs from boot and stays up after logout. Systemd restarts the daemon after an unexpected exit. The daemon waits for Discord and reconnects when the socket closes. Each refresh publishes or clears activity using the selected data sources.

Add `--test` for a one-shot update that checks Discord's acknowledgment. Both `setup CLIENT_ID --test` and `--once` send the same activity or clear request as the daemon. If Discord is closed or rejects the update, the test exits with an error and the saved service configuration remains available. Check the service and retry with `--once` when Discord is running.

```bash
systemctl --user status linux-discord-rich-presence.service
loginctl show-user "$(id -un)" -p Linger
journalctl --user -u linux-discord-rich-presence.service -n 40
```

If `client_id` is a directory, setup reports the path. Remove the empty directory with `rmdir` and rerun setup. If setup reports a missing service, run `bash install.sh --default` first. If your system rejects enabling linger, the service is still enabled for login and setup reports the boot configuration error.

To stop automatic publishing, run `bash install.sh --uninstall startup`. Lingering is a user-wide systemd setting that can also support other services.

## Daemon usage

```bash
linux-discord-rich-presence                 # run in the foreground
linux-discord-rich-presence --once          # require one acknowledged update
linux-discord-rich-presence --dry-run       # preview the redacted JSON
linux-discord-rich-presence --state-dir DIR # override the optional ACC state path
linux-discord-rich-presence --socket PATH   # use a specific Discord IPC socket
linux-discord-rich-presence --interval 30   # set refresh seconds (default 15)
linux-discord-rich-presence --client-id ID  # override the ID for this invocation
linux-discord-rich-presence --help          # also -h
linux-discord-rich-presence --version       # also -V
```

The daemon resolves the ID from `--client-id`, `DRP_CLIENT_ID`, then the setup file. The optional ACC path resolves from `--state-dir`, `ACC_TRACKER_STATE_DIR`, then the standard tracker location. Socket discovery checks `discord-ipc-0..9` under `$XDG_RUNTIME_DIR` (or `/run/user/<uid>`), its `snap.*` subdirectories, and `/tmp`.

## Environment variables

| Variable | Meaning | Default | Where read/written |
| --- | --- | --- | --- |
| `DRP_CLIENT_ID` | Discord application client id used to publish rich presence | none (falls back to the `--client-id` flag, then `~/.config/linux-discord-rich-presence/client_id` written by `setup`) | Read in `src/main.rs` (`resolve_client_id`); documented in `--help`; the installer prints a notice when the variable already exists in the user's environment or shell/system configuration |
| `DRP_CODEX_HOMES` | Colon-separated list of Codex homes that overrides automatic Codex home discovery for the token stats source | none (falls back to `CODEX_HOME`, then `~/.codex` and `~/.codex-account-*`) | Read in `src/token_stats.rs`; set for the systemd user unit via `Environment=DRP_CODEX_HOMES=...` |

`ACC_TRACKER_STATE_DIR` (owned by linux_agent_command_center) is also read to locate the optional ACC tracker state directory.

## Development

```bash
cargo test                   # unit and mock IPC tests using the installed collector
bash tests/install_cli.sh    # discovery and invalid installer argument checks
bash tests/counter_checkout.sh # clean and repeated dependency installation
```

Set `CODEX_TOKEN_COUNTER_DIR` to test against a collector source checkout.

All programs in this stack are written in Rust unless otherwise mentioned (see the mt_stack language policy); Bash remains only for the installer glue required by the shared installer framework.

## Status

See `MIGRATION.md` in mt_stack for the registry status of this project.

## Frequently asked questions

### What does the Discord presence show?

With ACC it shows combined harness usage and activity metrics.
Standalone mode shows Codex usage over the last 24 hours.

### Does it share project names or credentials?

The presence payload excludes repository names, project paths, and credentials.
Check the privacy rules above for the fields included by this version.

### Can I preview installer components without Discord?

Yes. Run the [quickstart](#quickstart) to list the components from a fresh clone.
The catalog query does not start the service.

### What do I need to display the activity?

Install the daemon and its token counter dependency as your desktop user.
Configure your Discord application ID and enable activity sharing in Discord.

### Where does it read the activity data?

ACC supplies aggregate usage from the tracker state directory.
The standalone counter reads each configured Codex home's `sessions/` directory.
Use `DRP_CODEX_HOMES` to select instances outside the default locations.

## License

MIT License — see [LICENSE.md](LICENSE.md). Provided "as is" without warranties — see [DISCLAIMER.md](DISCLAIMER.md).
