# Linux Discord Rich Presence — coding-agent activity for Discord

[![Last commit](https://img.shields.io/github/last-commit/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/commits/master)
[![Commit activity](https://img.shields.io/github/commit-activity/m/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/graphs/commit-activity)
[![Issues](https://img.shields.io/github/issues/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/issues)

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

Linux Discord Rich Presence is a Rust daemon that shows aggregate Agent Command Center activity in Discord over local IPC.

It reads the [Agent Command Center](https://github.com/mikaeltorni/linux_agent_command_center) tracker state.

While agents are running, the activity text is sent in this order:

```text
Agents running: 3
687 commits | 700M tokens | 13h01m total runtime | GPT-6.2 Sol (high) as favourite model - in the past 24 hours
```

| Field | ACC data |
| --- | --- |
| Agents running | Count of agents in the `RUNNING` phase in `agent_status_snapshot.json`. Older rows without a phase use the active flags. The status-bar total is a fallback when this snapshot is unavailable. |
| Commits and tokens | Calendar-day totals from `daily_activity.json` and `daily_token_usage.json` for the UTC days that intersect the trailing 24 hours. |
| Runtime | All-agent local-day totals from `daily_activity.json` as shown by AFK, with sampled agent seconds as a fallback. The portion of a previous day within the trailing window is estimated from its daily total. |
| Favorite | Most common model among snapshot agents with activity in the trailing 24 hours in `model_status_bar.json`, followed by the most common recorded effort for that model when available. |

The running count has its own field so it stays visible in the compact card. The second field separates the four metrics with pipes. Tokens use the AFK display’s precision. Project and repository names and paths, agent identities and kinds, star data, and credentials stay private.

## Repository dependency: ACC (agent_command_center)

This addon **depends on ACC** and inherits its data from the ACC tracker state directory (`~/.local/state/codex-agent-tracker`, overridable with `ACC_TRACKER_STATE_DIR`). The installer detects the actual prerequisite before acting:

- If the ACC state dir exists (ACC installed), the dependent installs normally and reuses it.
- If it is missing but a sibling `linux_agent_command_center` checkout exists, the installer runs only the required base component through the owning installer (`bash ../linux_agent_command_center/install.sh --select agent_tracker`), verifies the state dir afterwards, and then applies this addon.
- If the base cannot be produced (no ACC checkout and no state), dependent actions stop with an error naming the prerequisite. Discovery, `--detect`, `--uninstall` and `--export-selection` never auto-install anything.

On a clean machine, install ACC first, then this repository. Set `AGENT_COMMAND_CENTER_DIR` to use an explicit ACC checkout. The same dependency path applies to CLI, aggregate-menu and single-owner configuration actions.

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

In the Discord Developer Portal, create an application and copy its Application ID. Upload a Rich Presence image with the asset key `logo` to replace the default app image. Open Discord desktop and enable **Share your activity** in its Activity Privacy settings. [Discord Developer Portal](https://discord.com/developers/applications)

```bash
read -r -s -p 'Discord Application ID: ' discord_app_id
printf '\n'
linux-discord-rich-presence setup "$discord_app_id" --test
unset discord_app_id
```

`setup CLIENT_ID` validates the 17–20 digit ID and atomically saves it with mode `0600` under `${XDG_CONFIG_HOME:-$HOME/.config}/linux-discord-rich-presence/client_id`. It enables and starts the systemd user service and enables lingering so the user manager runs from boot and stays up after logout. Systemd restarts the daemon after an unexpected exit. The daemon waits for Discord and reconnects when the socket closes. It clears the activity on the next refresh after the last agent stops and publishes it again when an agent starts.

Add `--test` for a one-shot update that checks Discord's acknowledgment. Both `setup CLIENT_ID --test` and `--once` request an activity clear when zero agents are running. If Discord is closed or rejects the update, the test exits with an error and the saved service configuration remains available. Check the service and retry with `--once` when Discord is running.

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
linux-discord-rich-presence --dry-run       # preview the JSON (activity: null when idle)
linux-discord-rich-presence --state-dir DIR # override the ACC tracker directory
linux-discord-rich-presence --socket PATH   # use a specific Discord IPC socket
linux-discord-rich-presence --interval 30   # set refresh seconds (default 15)
linux-discord-rich-presence --client-id ID  # override the ID for this invocation
linux-discord-rich-presence --help          # also -h
linux-discord-rich-presence --version       # also -V
```

The daemon resolves the ID from `--client-id`, `DISCORD_RICH_PRESENCE_CLIENT_ID`, then the setup file. The ACC directory defaults to `$ACC_TRACKER_STATE_DIR`, then `$XDG_STATE_HOME/codex-agent-tracker`, then `~/.local/state/codex-agent-tracker`. Socket discovery checks `discord-ipc-0..9` under `$XDG_RUNTIME_DIR` (or `/run/user/<uid>`), its `snap.*` subdirectories, and `/tmp`.

## Development

```bash
cargo test                 # unit + mock-IPC-socket integration tests
bash tests/install_cli.sh  # installer CLI contract (isolated HOME, side-effect-free modes)
```

All programs in this stack are written in Rust unless otherwise mentioned (see the mt_stack language policy); Bash remains only for the installer glue required by the shared installer framework.

## Status

See `MIGRATION.md` in mt_stack for the registry status of this project.

## Frequently asked questions

### What does the Discord presence show?

It summarizes Agent Command Center activity, including token counts, runtime,
and commits over the last 24 hours, plus the number of active agents.

### Does it share project names or credentials?

The presence payload excludes repository names, project paths, and credentials.
Check the privacy rules above for the fields included by this version.

### Can I preview installer components without Discord?

Yes. Run the [quickstart](#quickstart) to list the components from a fresh clone.
The catalog query does not start the service.

### What do I need to display the activity?

Set up Agent Command Center, run the daemon as a desktop user, and configure
your Discord application ID. Enable activity sharing in the Discord desktop app.

### Where does it read the activity data?

It reads Agent Command Center's tracker state. Set `ACC_TRACKER_STATE_DIR`
when that state is stored somewhere other than the default directory.

## License

MIT License — see [LICENSE.md](LICENSE.md). Provided "as is" without warranties — see [DISCLAIMER.md](DISCLAIMER.md).
