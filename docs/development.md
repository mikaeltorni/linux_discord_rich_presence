# Linux Discord Rich Presence development guide

Developer notes for [Linux Discord Rich Presence](../README.md). See also the [configuration reference](configuration.md).

## Run the tests

```bash
cargo test                       # unit tests and tests against a mock Discord socket
bash tests/install_cli.sh        # installer discovery and invalid arguments
bash tests/counter_checkout.sh   # clean and repeated token counter installation
```

Set `CODEX_TOKEN_COUNTER_DIR` to test against another token counter checkout.

## Code layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Commands and the update loop |
| `src/acc_stats.rs` | ACC activity data |
| `src/token_stats.rs` | Token counter queries and Codex home lookup |
| `src/presence.rs` | Card text |
| `src/ipc.rs` | Discord socket connection |
| `src/setup.rs` | Saved ID and service setup |
| `lib/presence_setup.sh`, `installer/components.sh` | Build, installation and component list |

The programs are written in Rust. Bash is used only for the shared installer framework, whose bundled copy is in `.installer-support/`.

`tests/no_secrets_in_repo.rs` fails if a real application ID is committed. Tests use synthetic IDs.
