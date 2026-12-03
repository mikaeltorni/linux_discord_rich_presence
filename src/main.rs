//! linux-discord-rich-presence — redacted Discord rich presence from ACC stats.
//!
//! Reads aggregate 24-hour statistics from the ACC (Agent Command Center)
//! tracker state directory and publishes them to Discord over the local IPC
//! socket. Only redacted aggregates are published: no repository names, agent
//! types, model names or star data.

use linux_discord_rich_presence::acc_stats;
use linux_discord_rich_presence::ipc;
use linux_discord_rich_presence::presence;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

/// Parsed command-line arguments.
struct Args {
    /// ACC tracker state directory.
    state_dir: PathBuf,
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
    "linux-discord-rich-presence — redacted Discord rich presence from ACC stats (Linux only)\n\
     Usage: linux-discord-rich-presence [OPTIONS]\n\
     Options:\n\
     \x20 --state-dir DIR   ACC tracker state dir (default: $ACC_TRACKER_STATE_DIR or\n\
     \x20                   $XDG_STATE_HOME/codex-agent-tracker or ~/.local/state/codex-agent-tracker)\n\
     \x20 --socket PATH     Discord IPC socket (default: auto-discover discord-ipc-0..9)\n\
     \x20 --client-id ID    Discord application client id (or $DISCORD_RICH_PRESENCE_CLIENT_ID\n\
     \x20                   or ~/.config/linux-discord-rich-presence/client_id)\n\
     \x20 --interval SECS   Update interval in seconds (default: 15)\n\
     \x20 --once            Send one presence update and exit\n\
     \x20 --dry-run         Print the redacted payload as JSON without connecting\n\
     \x20 --help            Show this help\n\
     \x20 --version         Show the version"
}

/// Default ACC tracker state directory.
///
/// Parameters: none.
/// Returns: env override, XDG state home path, or ~/.local/state fallback.
fn default_state_dir() -> PathBuf {
    println!("default_state_dir parameters=none");
    if let Some(dir) = std::env::var_os("ACC_TRACKER_STATE_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(xdg).join("codex-agent-tracker");
    }
    home.join(".local/state/codex-agent-tracker")
}

/// Resolve the Discord application client id from args, env, or config file.
///
/// Parameters: args - parsed CLI arguments.
/// Returns: Some(client id) when configured, else None.
fn resolve_client_id(args: &Args) -> Option<String> {
    println!("resolve_client_id parameters args_client_id={:?}", args.client_id);
    if let Some(id) = &args.client_id {
        return Some(id.clone());
    }
    if let Some(id) = std::env::var_os("DISCORD_RICH_PRESENCE_CLIENT_ID") {
        return Some(id.to_string_lossy().into_owned());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let file = home.join(".config/linux-discord-rich-presence/client_id");
    std::fs::read_to_string(file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parse raw CLI arguments into Args.
///
/// Parameters: argv - argument slice without the program name.
/// Returns: Ok(Args) on success, Err(message) on malformed input.
fn parse_args(argv: &[String]) -> Result<Args, String> {
    println!("parse_args parameters argv={argv:?}");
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
            "--state-dir" => args.state_dir = PathBuf::from(take(&mut i)?),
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
    println!("parse_args return=Ok");
    Ok(args)
}

/// Build the redacted payload for the current window without any socket I/O.
///
/// Parameters: args - parsed CLI arguments; now - current epoch seconds.
/// Returns: SET_ACTIVITY payload JSON.
fn build_payload(args: &Args, now: i64) -> serde_json::Value {
    let stats = acc_stats::load_stats(&args.state_dir, now);
    let activity = presence::build_activity(&stats, now);
    presence::build_set_activity(std::process::id(), &activity, &format!("ldrp-{now}"))
}

/// Run the daemon or single-shot update.
///
/// Parameters: args - parsed CLI arguments.
/// Returns: process exit code.
fn run(args: &Args) -> i32 {
    println!("run parameters state_dir={:?} once={} dry_run={}", args.state_dir, args.once, args.dry_run);
    let now = acc_stats::now_epoch();
    if args.dry_run {
        println!("{}", serde_json::to_string_pretty(&build_payload(args, now)).unwrap_or_default());
        return 0;
    }
    if args.once {
        let socket = match &args.socket {
            Some(s) => s.clone(),
            None => match ipc::find_discord_socket() {
                Some(s) => s,
                None => {
                    eprintln!("ERROR: no Discord IPC socket found (is Discord running?)");
                    return 1;
                }
            },
        };
        let client_id = match resolve_client_id(args) {
            Some(id) => id,
            None => {
                eprintln!("ERROR: no Discord client id configured (use --client-id, DISCORD_RICH_PRESENCE_CLIENT_ID or ~/.config/linux-discord-rich-presence/client_id)");
                return 1;
            }
        };
        return match ipc::run_once(&args.state_dir, &socket, &client_id, now) {
            Ok(_) => {
                println!("run return=0 (single update sent)");
                0
            }
            Err(e) => {
                eprintln!("ERROR: {e}");
                1
            }
        };
    }
    // Daemon loop: reconnect whenever the socket disappears or breaks.
    loop {
        let now = acc_stats::now_epoch();
        let socket = args.socket.clone().or_else(ipc::find_discord_socket);
        let client_id = resolve_client_id(args);
        match (socket, client_id) {
            (Some(socket), Some(client_id)) => {
                if let Err(e) = ipc::run_once(&args.state_dir, &socket, &client_id, now) {
                    println!("daemon cycle error: {e}");
                }
            }
            (socket, client_id) => {
                println!(
                    "daemon waiting: socket_found={} client_id_configured={}",
                    socket.is_some(),
                    client_id.is_some()
                );
            }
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
    println!("main parameters argv={argv:?}");
    match parse_args(&argv[1..]) {
        Ok(args) => {
            let code = run(&args);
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
