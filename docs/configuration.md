# Linux Discord Rich Presence configuration and commands

Reference for [Linux Discord Rich Presence](../README.md).

## Daemon commands

| Command or option | What it does |
| --- | --- |
| `linux-discord-rich-presence` | Run in the foreground |
| `setup CLIENT_ID` | Save the application ID, enable the service and turn on lingering |
| `setup CLIENT_ID --test` | Also send one update and check Discord's reply |
| `--once` | Send one update, check the reply and exit |
| `--dry-run` | Print the card data as JSON without connecting |
| `--state-dir DIR` | Use another ACC data folder |
| `--socket PATH` | Use a specific Discord socket |
| `--interval SECS` | Seconds between updates; default 15 |
| `--client-id ID` | Use this application ID for one run |
| `--help`, `-h` | Show usage |
| `--version`, `-V` | Show the version |

`--test` and `--once` send the same card, or clear it if there is nothing to show. If Discord is closed or rejects the update, they exit with an error. A failed test keeps the saved ID.

## Environment variables

| Variable | Default | What it does |
| --- | --- | --- |
| `DRP_CLIENT_ID` | saved ID | Discord application ID |
| `DRP_CODEX_HOMES` | unset | Codex homes as absolute paths separated by colons |
| `CODEX_HOME` | unset | One Codex home |
| `ACC_TRACKER_STATE_DIR` | see below | ACC data folder; the name belongs to Agent Command Center |
| `CODEX_TOKEN_COUNTER_DIR` | a sibling checkout, then `~/projects/linux_codex_token_counter_dep` | Installer only: token counter checkout to use |
| `ISC_FUNCTIONS_DIR` | bundled support files | Installer development only |
| `XDG_CONFIG_HOME` | `~/.config` | Base folder for the saved ID |
| `XDG_STATE_HOME` | `~/.local/state` | Base folder for ACC data |
| `XDG_RUNTIME_DIR` | `/run/user/<uid>` | Where to look for the Discord socket |

The installer prints a notice if `DRP_CLIENT_ID` or `DRP_CODEX_HOMES` is already set on your system.

### Which value is used

- **Application ID:** `--client-id`, then `DRP_CLIENT_ID`, then the saved file.
- **ACC data folder:** `--state-dir`, then `ACC_TRACKER_STATE_DIR`, then `${XDG_STATE_HOME:-$HOME/.local/state}/codex-agent-tracker`.
- **Codex homes:** `DRP_CODEX_HOMES`, then `CODEX_HOME`, then `~/.codex` plus numbered `~/.codex-account-N` folders. Each home contains a `sessions/` folder.
- **Discord socket:** `discord-ipc-0` to `discord-ipc-9` in the runtime folder, its `snap` subfolders, and `/tmp`.

To test other Codex homes:

```bash
DRP_CODEX_HOMES="$HOME/.codex:$HOME/.codex-account-2" linux-discord-rich-presence --dry-run
```

### Set variables for the service

Run `systemctl --user edit linux-discord-rich-presence.service` and add:

```ini
[Service]
Environment=DRP_CODEX_HOMES=/home/you/.codex:/home/you/.codex-account-2
```

Then run `systemctl --user restart linux-discord-rich-presence.service`.

## Files and service

| Path | Purpose |
| --- | --- |
| `~/.local/bin/linux-discord-rich-presence` | The program |
| `~/.config/linux-discord-rich-presence/client_id` | Saved application ID, mode `0600` |
| `~/.config/systemd/user/linux-discord-rich-presence.service` | The background service |

`setup` checks that the ID has 17 to 20 digits and replaces the file in one step. Keep the ID out of public repositories.

## Installer commands

| Command | Behavior |
| --- | --- |
| `bash install.sh` | Open the menu in a terminal; otherwise use the default selection |
| `bash install.sh --help` | Show usage |
| `bash install.sh --list-components` | List components without changes |
| `bash install.sh --default` | Install the program and enable startup |
| `bash install.sh --select startup` | Install the program and enable only this component |
| `bash install.sh --all` | Install the program and every component |
| `bash install.sh --detect` | Show what is installed |
| `bash install.sh --reconfigure startup` | Apply the startup setting again |
| `bash install.sh --uninstall startup` | Stop and disable the service |
| `bash install.sh --export-selection` | Print the selection as JSON without applying it |

If a parent installer runs this with `sudo`, it continues as your desktop user. The token counter is reused when installed. Otherwise only its `token_counter` component is installed. With a local checkout of it, that step works offline. Listing and removing components never installs it.

### Remove everything

```bash
bash install.sh --uninstall startup
rm ~/.local/bin/linux-discord-rich-presence
rm ~/.config/systemd/user/linux-discord-rich-presence.service
rm -r ~/.config/linux-discord-rich-presence
systemctl --user daemon-reload
```

Lingering stays on, because other services may rely on it. If nothing else does, turn it off with `loginctl disable-linger`.

## Troubleshooting

```bash
systemctl --user status linux-discord-rich-presence.service
loginctl show-user "$(id -un)" -p Linger
journalctl --user -u linux-discord-rich-presence.service -n 40
```

| Problem | What to do |
| --- | --- |
| Setup reports a missing service | Run `bash install.sh --default` first |
| Setup says `client_id` is a directory | Remove the empty folder with `rmdir`, then run setup again |
| Your system refuses lingering | The service still starts at login; setup reports the boot error |
| Test fails because Discord is closed | Start Discord, then run `linux-discord-rich-presence --once` |

The service restarts after an unexpected exit and waits for Discord to appear. It reconnects if the connection closes.
