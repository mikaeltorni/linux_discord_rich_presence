# Linux Discord Rich Presence — coding-agent activity for Discord

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

Linux Discord Rich Presence is a Rust daemon that shows aggregate Agent Command Center activity in Discord over local IPC.

Your Discord profile shows totals for the last 24 hours, such as how many coding agents are running and how many tokens they used. A daemon is a program that runs in the background, and IPC is a local connection between two programs on your computer. It is for developers who want to share their coding-agent activity without sharing project names. [Linux Agent Command Center](https://github.com/mikaeltorni/linux_agent_command_center) (ACC) is optional: without it, the card shows your Codex token use.

[![Last commit](https://img.shields.io/github/last-commit/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/commits/master)
[![Commit activity](https://img.shields.io/github/commit-activity/m/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/graphs/commit-activity)
[![Issues](https://img.shields.io/github/issues/mikaeltorni/linux_discord_rich_presence)](https://github.com/mikaeltorni/linux_discord_rich_presence/issues)

[Requirements](#requirements-for-linux-discord-rich-presence) · [Installation](#installation) · [Discord setup](#connect-the-daemon-to-discord) · [Configuration](#configuration-and-environment-variables) · [FAQ](#frequently-asked-questions)

## Features

- Shows running agents, Git commits, tokens, total runtime and favourite model when ACC is present.
- Shows Codex tokens for the last 24 hours when ACC is not present.
- Leaves out project names, paths, agent identities and credentials.
- Starts at login and reconnects when Discord restarts.
- Lets you preview the exact card before anything is sent.

With ACC, the card reads like this:

```text
1 running | 5 commits | 42K tokens | 50m total runtime | GPT-6.2 Sol as favourite model
```

Without ACC, it reads `42K tokens`.

This is a status display for coding agents. It is not a Discord bot, and it does not show games or music.

## Requirements for Linux Discord Rich Presence

| Need | Details |
| --- | --- |
| Operating system | Linux with a systemd user session |
| Discord | The desktop app, running, with activity sharing turned on |
| Discord application ID | Free, from the [Discord Developer Portal](https://discord.com/developers/applications) |
| Rust | 1.75 or newer with `cargo`, to build the daemon |
| Git and Python 3 | Used by the installer and the token counter |
| Token counter | [Linux Codex Token Counter Dependency](https://github.com/mikaeltorni/linux_codex_token_counter_dep); installed automatically when missing |
| Agent Command Center | Optional |

## Installation

Run this as your normal desktop user:

```bash
git clone https://github.com/mikaeltorni/linux_discord_rich_presence.git
cd linux_discord_rich_presence
bash install.sh
```

A menu opens in a terminal. It has one optional component, `startup`, which starts the daemon at login and is on by default. The program is installed as `~/.local/bin/linux-discord-rich-presence`.

```bash
bash install.sh --list-components   # look without installing
bash install.sh --default           # install without the menu
bash install.sh --select ""         # install without starting at login
```

This project has its own installer and is not in the Mt_stack menu.

### Verify, update and uninstall

```bash
bash install.sh --detect
systemctl --user status linux-discord-rich-presence.service
```

To update, run `git pull`, then `bash install.sh --default`, then `systemctl --user restart linux-discord-rich-presence.service`.

To stop publishing, run `bash install.sh --uninstall startup`. This stops and disables the service but leaves the program and your saved ID in place. For full removal, see the [removal steps](docs/configuration.md#remove-everything).

## Connect the daemon to Discord

1. Create an application in the [Discord Developer Portal](https://discord.com/developers/applications). Its name becomes the card title, for example *Agent Activity - Past 24 Hours*.
2. Copy its application ID. If you want an image, upload a Rich Presence image with the asset key `logo`.
3. Open Discord and turn on **Share your activity** in its Activity Privacy settings.
4. Save the ID and send a test:

```bash
read -r -s -p 'Discord Application ID: ' discord_app_id
printf '\n'
linux-discord-rich-presence setup "$discord_app_id" --test
unset discord_app_id
```

Setup stores the ID in a file only you can read. It also enables the service and turns on *lingering*, a system setting that lets your user services run from boot and after logout.

### Everyday commands

```bash
linux-discord-rich-presence --dry-run   # preview, without contacting Discord
linux-discord-rich-presence --once      # send one update and check the reply
linux-discord-rich-presence             # run in the foreground
```

All options are in the [command reference](docs/configuration.md#daemon-commands).

## Configuration and environment variables

All variables are optional once you have saved your ID.

| Variable | Default | What it does |
| --- | --- | --- |
| `DRP_CLIENT_ID` | the ID saved by `setup` | Discord application ID |
| `DRP_CODEX_HOMES` | unset | Codex folders to count, separated by colons |
| `CODEX_HOME` | `~/.codex` and `~/.codex-account-N` | A single Codex folder; ignored if `DRP_CODEX_HOMES` is set |
| `ACC_TRACKER_STATE_DIR` | `~/.local/state/codex-agent-tracker` | Folder with ACC activity data |

The background service does not see variables from your shell. The [configuration reference](docs/configuration.md#set-variables-for-the-service) shows how to set them for it.

## Frequently asked questions

### What does the Discord presence show?

With ACC it shows combined usage and activity for all your agents. Without ACC it shows Codex tokens over the last 24 hours. The [activity reference](docs/activity-data.md) explains how each number is counted.

### Does it share project names or credentials?

No. Repository names, project paths, agent identities and credentials are left out. Run `linux-discord-rich-presence --dry-run` to see what would be sent.

### Can I preview installer components without Discord?

Yes. Run `bash install.sh --list-components` from a fresh clone. It does not start the service or contact Discord.

### What do I need to display the activity?

You need the daemon, its token counter, a Discord application ID and the running desktop app. Activity sharing must be on in Discord.

### Where does it read the activity data?

It reads ACC's totals from its state folder. Without them it reads the `sessions/` folder in each Codex home. Set `DRP_CODEX_HOMES` for Codex homes in other places.

### Why does no card appear in Discord?

The card is hidden when there is nothing to report: no running agents with ACC, or no tokens without it. Otherwise run `linux-discord-rich-presence --once` to see the error. The [troubleshooting section](docs/configuration.md#troubleshooting) covers service and setup problems.

## Related projects

- [Linux Agent Command Center](https://github.com/mikaeltorni/linux_agent_command_center) supplies the combined agent activity.
- [Linux Codex Token Counter Dependency](https://github.com/mikaeltorni/linux_codex_token_counter_dep) counts tokens and commits.
- [Mt_stack](https://github.com/mikaeltorni/mt_stack) lists the related Linux setup projects.

## Development and license

See the [development guide](docs/development.md) for tests. Released under the [MIT License](LICENSE.md) without warranty; read the [disclaimer](DISCLAIMER.md) before relying on it.
