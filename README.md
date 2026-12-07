# Linux Discord Rich Presence (redacted, ACC-driven)

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

Linux Discord Rich Presence is a Linux-only Rust daemon that publishes a **redacted** Discord rich presence built from [Agent Command Center](https://github.com/mikaeltorni/agent_command_center) (ACC) tracker state. It shows aggregate 24-hour activity — nothing that identifies your projects, agents or models.

The presence shows exactly:

| Field | Source (ACC state) | Published as |
| --- | --- | --- |
| Tokens in the past 24 hours | `daily_token_usage.json` (per-day totals, windowed) | `tokens/24h: 726.27M` |
| Agent runtime in the past 24 hours | `daily_agent_runtime.json` (`coverage` intervals clipped to the window) | `runtime/24h: 8h25m` |
| Commits in the past 24 hours | `daily_activity.json` → `daily.commits` only | `commits/24h: 648` |
| Agents running right now | `agent_status_snapshot.json` (count of `run_active`/`active_turn`) | `agents running: 3` |
| Favorite model | `state.json` agent `model_name` usage in the window | `favorite model: hidden` |

## Privacy / redaction contract

The published Discord activity never contains:

- repository or project names or paths (the per-project maps in ACC state are never read),
- agent types or harness kinds (only a bare count of running agents),
- model names (the favorite model is computed internally and published as the fixed label `hidden`),
- star/star-actor data (the `stars` counters in `daily_activity.json` are never read),
- tokens, secrets or any other credential material.

The integration test `tests/presence_pipeline.rs` feeds fixture state containing secret model names, project paths, actor names and harness kinds through a mock Discord IPC socket and asserts none of them appear in the emitted `SET_ACTIVITY` payload.

## Repository dependency: ACC (agent_command_center)

This addon **depends on ACC** and inherits its data from the ACC tracker state directory (`~/.local/state/codex-agent-tracker`, overridable with `ACC_TRACKER_STATE_DIR`). The installer detects the actual prerequisite before acting:

- If the ACC state dir exists (ACC installed), the dependent installs normally and reuses it.
- If it is missing but a sibling `agent_command_center` checkout exists, the installer runs only the required base component through the owning installer (`bash ../agent_command_center/install.sh --select agent_tracker`), verifies the state dir afterwards, and then applies this addon.
- If the base cannot be produced (no ACC checkout and no state), dependent actions stop with an error naming the prerequisite. Discovery, `--detect`, `--uninstall` and `--export-selection` never auto-install anything.

On a clean machine, install ACC first, then this repository. The same dependency path applies to CLI, aggregate-menu and single-owner configuration actions.

## Installation

```bash
bash install.sh --list-components   # inspect components (side-effect free)
bash install.sh --default           # core + default-on components (startup enabled)
bash install.sh --select startup    # core + only the startup component
bash install.sh --all               # core + every component
bash install.sh --detect            # installed-state report (side-effect free)
bash install.sh --reconfigure startup
bash install.sh --uninstall startup
bash install.sh --export-selection  # resolved selection JSON (side-effect free)
```

The core builds the Rust binary (`cargo build --release`), installs it to `~/.local/bin/linux-discord-rich-presence`, and installs the systemd user unit `~/.config/systemd/user/linux-discord-rich-presence.service`. The **default-on `startup` component** runs `systemctl --user enable --now linux-discord-rich-presence.service`, so the presence daemon starts at login — this is the default answer ("yes") to "start on system startup". `--uninstall startup` disables it again. The installer is sudo-free in user mode; when invoked under sudo it re-execs as the target desktop user.

### Discord application

Create an application at <https://discord.com/developers/applications> (about one minute, no server or hosting involved — the id is just an identifier), add a Rich Presence asset named `logo`, then run the one-command setup:

```bash
linux-discord-rich-presence setup <CLIENT_ID> --test
```

`setup` validates the id (17–20 digits), saves it to `~/.config/linux-discord-rich-presence/client_id` with mode `0600` (directory `0700`), prints only a masked form (`…5678`), and with `--test` immediately sends one presence update so you see any Discord error (e.g. `Invalid Client ID`). The id is **never written into the repository** — the repo's `.gitignore` lists `client_id` and `tests/no_secrets_in_repo.rs` fails if any 15+ digit secret is ever committed. The running daemon picks the saved id up on its next 15-second cycle; no restart needed. You can also pass the id per-run via `--client-id` or `DISCORD_RICH_PRESENCE_CLIENT_ID` without saving it.

Without a client id the daemon stays alive and waits, logging what is missing.

## Troubleshooting "presence did not show up"

1. **Client id missing** — the daemon only connects when a client id is configured (`--client-id`, `DISCORD_RICH_PRESENCE_CLIENT_ID`, or `~/.config/linux-discord-rich-presence/client_id`). Run `linux-discord-rich-presence --once` and read the error: `no Discord client id configured` means exactly that. Discord closes the IPC connection with `{"code":4000,"message":"Invalid Client ID"}` when the id is wrong — the daemon surfaces that message. If `~/.config/linux-discord-rich-presence/client_id` was accidentally created as a directory, `setup` says so and names the fix (`rmdir` it, then re-run `setup`); never create that path by hand — `setup` creates the file itself.
2. **Asset missing** — upload a rich-presence asset named `logo` in the Discord application's Rich Presence settings; otherwise Discord rejects the activity with an asset error (surfaced the same way).
3. **Discord setting** — in Discord, User Settings → Activity Privacy → "Share your activity" must be on.
4. **Discord running** — the socket `discord-ipc-0..9` must exist under `$XDG_RUNTIME_DIR` (including `snap.*` subdirectories) or `/tmp`; start Discord first.
5. **Service state** — `systemctl --user is-active linux-discord-rich-presence.service` should be `active`; `systemctl --user restart linux-discord-rich-presence.service` after changing the binary or config.

## Daemon usage

```bash
linux-discord-rich-presence                 # daemon: update every 15s, reconnect as needed
linux-discord-rich-presence --once          # send one update and exit
linux-discord-rich-presence --dry-run       # print the redacted payload, no connection
linux-discord-rich-presence --state-dir DIR # override ACC state dir
linux-discord-rich-presence --socket PATH   # override IPC socket
linux-discord-rich-presence --interval 30   # update interval in seconds
```

The IPC socket is auto-discovered as `discord-ipc-0..9` under `$XDG_RUNTIME_DIR`, its `snap.*` subdirectories (snap Discord uses `$XDG_RUNTIME_DIR/snap.discord/`), and `/tmp`; when `XDG_RUNTIME_DIR` is unset (systemd user units) it falls back to `/run/user/<uid>`. The `timestamps.start` field is set to `now - runtime/24h`, so Discord's elapsed timer mirrors the 24h agent runtime.

## Development

```bash
cargo test                 # unit + mock-IPC-socket integration tests
bash tests/install_cli.sh  # installer CLI contract (isolated HOME, side-effect-free modes)
```

All programs in this stack are written in Rust unless otherwise mentioned (see the mt_stack language policy); Bash remains only for the installer glue required by the shared installer framework.

## Status

This repository is currently local and unpublished; it is not yet in the mt_stack active registry (`repositories.json` requires a verified public GitHub id and default branch). See `MIGRATION.md` in mt_stack for the pending-candidate note.

## License

MIT License — see [LICENSE.md](LICENSE.md). Provided "as is" without warranties — see [DISCLAIMER.md](DISCLAIMER.md).
