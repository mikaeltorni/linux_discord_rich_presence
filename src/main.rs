//! linux-discord-rich-presence — redacted Discord rich presence from Codex usage.
//!
//! Reads aggregate 24-hour statistics from the ACC (Agent Command Center)
//! tracker state directory and publishes them to Discord over the local IPC
//! socket. It publishes aggregate stats and the
//! favorite model with its reasoning effort.

use linux_discord_rich_presence::acc_stats;
use linux_discord_rich_presence::ipc;
use linux_discord_rich_presence::presence;
use linux_discord_rich_presence::setup;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

/// Parsed top-level action.
enum Action {
    /// Normal run modes (daemon, --once, --dry-run).
    Run(Args),
    /// Save the ID, enable startup, and optionally test Discord IPC.
    Setup { client_id: String, test: bool },
}

/// Parsed command-line arguments.
struct Args {
    /// ACC tracker state directory.
    state_dir: Option<PathBuf>,
    /// Explicit IPC socket path, if given.
    socket: Option<PathBuf>,
    /// Discord application client id, if given.
    client_id: Option<String>,
    /// Update interval in seconds.
    interval: u64,
    /// Send one update and exit.
    once: bool,
    /// Print the payload without connecting.
    dry_run: bool,
}

/// Usage text for --help and parse errors.
///
/// Parameters: none.
/// Returns: static usage string.
fn usage() -> &'static str {
    println!("usage parameters=none");
    let help = "linux-discord-rich-presence — redacted Discord rich presence from Codex usage (Linux only)\n\
     Usage: linux-discord-rich-presence [OPTIONS]\n\
     Options:\n\
     \x20 --state-dir DIR   Override the automatically discovered optional ACC state directory\n\
     \x20 DISCORD_CODEX_HOMES overrides Codex home discovery with a colon-separated list.\n\
     \x20 --socket PATH     Discord IPC socket (default: auto-discover discord-ipc-0..9)\n\
     \x20 --client-id ID    Discord application client id (or $DISCORD_RICH_PRESENCE_CLIENT_ID\n\
     \x20                   or ~/.config/linux-discord-rich-presence/client_id)\n\
     \x20 --interval SECS   Update interval in seconds (default: 15)\n\
     \x20 --once            Send one presence update and exit\n\
     \x20 --dry-run         Print the redacted payload as JSON without connecting\n\
     \x20 setup CLIENT_ID [--test]\n\
     \x20                   Save the Discord application client id to the user config\n\
     \x20                   (~/.config/linux-discord-rich-presence/client_id, mode 0600,\n\
     \x20                   never the repository), enable the daemon at boot, and\n\
     \x20                   optionally send a test update to Discord with --test\n\
     \x20 --help            Show this help\n\
     \x20 --version         Show the version";
    println!("usage return={help:?}");
    help
}

/// Locate optional ACC state from an override or the standard state location.
/// Parameters: none.
/// Returns: a tracker state path if an override, state home, or user home is available.
fn default_state_dir() -> Option<PathBuf> {
    println!("default_state_dir parameters=none");
    let result = std::env::var_os("ACC_TRACKER_STATE_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| {
                    std::env::var_os("HOME")
                        .filter(|value| !value.is_empty())
                        .map(|value| PathBuf::from(value).join(".local/state"))
                })
                .map(|path| path.join("codex-agent-tracker"))
        });
    println!("default_state_dir return={result:?}");
    result
}

/// Resolve the Discord application client id from args, env, or config file.
///
/// Parameters: args - parsed CLI arguments.
/// Returns: Some(client id) when configured, else None.
fn resolve_client_id(args: &Args) -> Option<String> {
    println!("resolve_client_id parameters args_client_id_configured={}", args.client_id.is_some());
    let id = args.client_id.clone()
        .or_else(|| std::env::var("DISCORD_RICH_PRESENCE_CLIENT_ID").ok())
        .or_else(|| std::fs::read_to_string(setup::client_id_file()).ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    println!("resolve_client_id return configured={}", id.is_some());
    id
}

/// Parse raw CLI arguments into an Action (setup subcommand or run flags).
///
/// Parameters: argv - argument slice without the program name.
/// Returns: Ok(Action) on success, Err(message) on malformed input.
fn parse_args(argv: &[String]) -> Result<Action, String> {
    println!("parse_args parameters argv={}", mask_argv(argv));
    if argv.first().map(|s| s.as_str()) == Some("setup") {
        let mut id: Option<String> = None;
        let mut test = false;
        let mut i = 1;
        while i < argv.len() {
            match argv[i].as_str() {
                "--test" => test = true,
                other if id.is_none() && !other.starts_with('-') => id = Some(other.to_string()),
                _ => return Err("unknown setup argument (expected CLIENT_ID [--test])".to_owned()),
            }
            i += 1;
        }
        let client_id = id.ok_or_else(|| {
            "missing CLIENT_ID (usage: linux-discord-rich-presence setup <CLIENT_ID> [--test])".to_string()
        })?;
        println!("parse_args return=Ok(Action::Setup) test={test}");
        return Ok(Action::Setup { client_id, test });
    }
    let mut args = Args {
        state_dir: default_state_dir(),
        socket: None,
        client_id: None,
        interval: 15,
        once: false,
        dry_run: false,
    };
    let mut i = 0;
    while i < argv.len() {
        let take = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            argv.get(*i)
                .cloned()
                .ok_or_else(|| format!("missing value for {}", argv[*i - 1]))
        };
        match argv[i].as_str() {
            "--state-dir" => args.state_dir = Some(PathBuf::from(take(&mut i)?)),
            "--socket" => args.socket = Some(PathBuf::from(take(&mut i)?)),
            "--client-id" => args.client_id = Some(take(&mut i)?),
            "--interval" => {
                let raw = take(&mut i)?;
                args.interval = raw.parse().map_err(|_| format!("invalid --interval value: {raw}"))?;
            }
            "--once" => args.once = true,
            "--dry-run" => args.dry_run = true,
            "--help" | "-h" => return Err("help".to_string()),
            "--version" | "-V" => return Err("version".to_string()),
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    println!("parse_args return=Ok(Action::Run)");
    Ok(Action::Run(args))
}

/// Render command-line diagnostics with client IDs obscured.
///
/// Parameters: argv - raw argument slice, whose values may contain an ID.
/// Returns: display string with setup and --client-id values redacted.
fn mask_argv(argv: &[String]) -> String {
    println!("mask_argv parameters argv_len={}", argv.len());
    let setup = argv.first().is_some_and(|arg| arg == "setup");
    let mut values = argv.to_vec();
    for (index, arg) in values.iter_mut().enumerate() {
        let id_option = index > 0 && argv[index - 1] == "--client-id";
        if id_option || (setup && index > 0 && arg != "--test") {
            *arg = setup::masked(arg);
        }
    }
    let result = format!("{values:?}");
    println!("mask_argv return={result}");
    result
}

/// Build the redacted payload for the current window without any socket I/O.
///
/// Parameters: args - parsed CLI arguments; now - current epoch seconds.
/// Returns: SET_ACTIVITY payload JSON.
fn build_payload(args: &Args, now: i64) -> serde_json::Value {
    println!("build_payload parameters state_dir={:?} now={now}", args.state_dir);
    let mut stats = args.state_dir.as_deref()
        .map(|path| acc_stats::load_stats(path, now))
        .unwrap_or_default();
    // ACC already includes Codex alongside the other harnesses.
    if stats.tokens_24h == 0 {
        stats.tokens_24h = linux_discord_rich_presence::token_stats::read_codex_tokens(now)
            .unwrap_or_default();
    }
    let activity = presence::build_activity(&stats, now);
    let result = presence::build_set_activity(std::process::id(), &activity, &format!("ldrp-{now}"));
    println!("build_payload return={result}");
    result
}

/// Publish or clear presence over IPC for --once and setup --test.
///
/// Parameters: args - parsed CLI arguments (client id may come from config).
/// Returns: process exit code (0 on success).
fn run_single(args: &Args) -> i32 {
    println!("run_single parameters state_dir={:?}", args.state_dir);
    let now = acc_stats::now_epoch();
    let socket = match &args.socket {
        Some(s) => s.clone(),
        None => match ipc::find_discord_socket() {
            Some(s) => s,
            None => {
                eprintln!("ERROR: no Discord IPC socket found (is Discord running?)");
                println!("run_single return=1");
                return 1;
            }
        },
    };
    let client_id = match resolve_client_id(args) {
        Some(id) => id,
        None => {
            eprintln!("ERROR: no Discord client id configured (run: linux-discord-rich-presence setup <CLIENT_ID>)");
            println!("run_single return=1");
            return 1;
        }
    };
    match ipc::send_once(&socket, &client_id, &build_payload(args, now)) {
        Ok(payload) => {
            if payload["args"]["activity"].is_null() {
                println!("No activity to show. Discord presence cleared.");
            }
            println!("run_single return=0 (update sent)");
            0
        }
        Err(e) => {
            eprintln!("ERROR: {e}");
            println!("run_single return=1");
            1
        }
    }
}

/// Save the ID, start the persistent user service and optionally test Discord IPC.
///
/// Parameters: client_id - raw client id; test - whether to send a test update.
/// Returns: process exit code.
fn run_setup(client_id: &str, test: bool) -> i32 {
    println!("run_setup parameters client_id={} test={test}", setup::masked(client_id));
    let path = match setup::save_client_id(client_id) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ERROR: {e}");
            println!("run_setup return=2");
            return 2;
        }
    };
    println!(
        "client id saved to {} (mode 0600, outside the repository; masked: {})",
        path.display(),
        setup::masked(client_id)
    );
    if let Err(error) = setup::enable_startup() {
        eprintln!("ERROR: {error}");
        println!("run_setup return=1");
        return 1;
    }
    println!("Discord presence service enabled for startup and running");
    if !test {
        println!("run_setup return=0");
        return 0;
    }
    let args = Args {
        state_dir: default_state_dir(),
        socket: None,
        client_id: Some(client_id.to_string()),
        interval: 15,
        once: true,
        dry_run: false,
    };
    let result = run_single(&args);
    println!("run_setup return={result}");
    result
}

/// Dispatch a parsed action.
///
/// Parameters: action - parsed Action.
/// Returns: process exit code.
fn dispatch(action: Action) -> i32 {
    match action {
        Action::Setup { client_id, test } => run_setup(&client_id, test),
        Action::Run(args) => run(&args),
    }
}

/// Run the daemon or single-shot update.
///
/// Parameters: args - parsed CLI arguments.
/// Returns: process exit code.
fn run(args: &Args) -> i32 {
    println!("run parameters state_dir={:?} once={} dry_run={}", args.state_dir, args.once, args.dry_run);
    if args.dry_run {
        let now = acc_stats::now_epoch();
        println!("{}", serde_json::to_string_pretty(&build_payload(args, now)).unwrap_or_default());
        println!("run return=0 (preview)");
        return 0;
    }
    if args.once {
        let result = run_single(args);
        println!("run return={result}");
        return result;
    }
    run_daemon(args);
}

/// Refresh presence using the same Discord connection until it needs replacing.
///
/// Parameters: args - daemon options, including the ACC directory and refresh interval.
/// Returns: never; systemd or the foreground user stops the daemon.
fn run_daemon(args: &Args) -> ! {
    println!("run_daemon parameters state_dir={:?} socket={:?} client_id_configured={} interval={}", args.state_dir, args.socket, args.client_id.is_some(), args.interval);
    let mut target = None;
    let mut stream = None;
    loop {
        let socket = args.socket.clone().or_else(ipc::find_discord_socket);
        let id = resolve_client_id(args);
        let current = socket.zip(id);
        if current != target {
            target = current;
            stream = None;
        }
        if let Some((socket, id)) = &target {
            if stream.is_none() {
                match ipc::connect_and_handshake(socket, id) {
                    Ok(connected) => stream = Some(connected),
                    Err(error) => eprintln!("Discord connection failed: {error}"),
                }
            }
            if let Some(connected) = stream.as_mut() {
                let payload = build_payload(args, acc_stats::now_epoch());
                match ipc::publish_payload(connected, &payload) {
                    Ok(_) => println!("Discord activity acknowledged"),
                    Err(error) => {
                        eprintln!("Discord update failed: {}", error.replace(id, "[redacted]"));
                        stream = None;
                    }
                }
            }
        } else {
            println!("Waiting for Discord IPC and a configured application ID");
        }
        sleep(Duration::from_secs(args.interval.max(1)));
    }
}

/// Program entry point: parse arguments and dispatch.
///
/// Parameters: none (reads std::env::args).
/// Returns: process exit code.
fn main() {
    let argv: Vec<String> = std::env::args().collect();
    println!("main parameters argv={}", mask_argv(&argv[1..]));
    match parse_args(&argv[1..]) {
        Ok(action) => {
            let code = dispatch(action);
            println!("main return={code}");
            std::process::exit(code);
        }
        Err(e) if e == "help" => {
            println!("{}", usage());
            std::process::exit(0);
        }
        Err(e) if e == "version" => {
            println!("linux-discord-rich-presence {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("ERROR: {e}\n\n{}", usage());
            std::process::exit(2);
        }
    }
}
