//! One-command setup: validate and save the Discord application client id.
//!
//! The id is stored only in the user's config home
//! (`$XDG_CONFIG_HOME/linux-discord-rich-presence/client_id`, directory 0700,
//! file 0600). It is never written into the repository, and all program output
//! shows only a masked form of it.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

/// Path of the client-id file inside the user's config home.
///
/// Parameters: none (uses $XDG_CONFIG_HOME, else ~/.config).
/// Returns: absolute path of the client-id file (outside any repository).
pub fn client_id_file() -> PathBuf {
    println!("client_id_file parameters=none");
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("linux-discord-rich-presence/client_id")
}

/// Validate a Discord application client id: 17–20 ASCII decimal digits.
///
/// Parameters: id - raw client id text.
/// Returns: Ok(()) when well-formed, Err(message) otherwise.
pub fn validate_client_id(id: &str) -> Result<(), String> {
    println!("validate_client_id parameters id={}", masked(id));
    if id.len() < 17 || id.len() > 20 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "invalid client id (expected 17-20 digits, got {} chars): {}",
            id.len(),
            masked(id)
        ));
    }
    println!("validate_client_id return=Ok(())");
    Ok(())
}

/// Mask a client id with a numeric suffix when it has a safe one.
///
/// Parameters: id - raw client id.
/// Returns: masked string like "…5678", or a fixed redaction marker.
pub fn masked(id: &str) -> String {
    println!("masked parameters id=[redacted]");
    let result = if id.len() >= 17 && id.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("…{}", &id[id.len() - 4..])
    } else {
        "[redacted]".to_owned()
    };
    println!("masked return={result}");
    result
}

/// Save the client id to the user config file with mode 0600 (dir 0700).
/// The target is always inside the config home, never inside a repository.
///
/// Parameters: id - raw client id (validated first).
/// Returns: Ok(path written) or Err(message).
pub fn save_client_id(id: &str) -> Result<PathBuf, String> {
    println!("save_client_id parameters id={}", masked(id));
    validate_client_id(id)?;
    let path = client_id_file();
    if path.is_dir() {
        return Err(format!(
            "{} exists as a directory — remove it with `rmdir {}` and re-run setup",
            path.display(),
            path.display()
        ));
    }
    let dir = path
        .parent()
        .ok_or_else(|| "client id path has no parent directory".to_string())?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("cannot set dir permissions: {e}"))?;
    let staged = dir.join(format!(".client_id.{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staged)
        .map_err(|error| format!("cannot stage {}: {error}", path.display()))?;
    let saved = file
        .set_permissions(fs::Permissions::from_mode(0o600))
        .and_then(|()| writeln!(file, "{id}"))
        .and_then(|()| fs::rename(&staged, &path));
    if let Err(error) = saved {
        let _ = fs::remove_file(&staged);
        return Err(format!("cannot write {}: {error}", path.display()));
    }
    println!("save_client_id return={} (mode 0600)", path.display());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        assert!(validate_client_id("123456789012345678").is_ok());
        assert!(validate_client_id("12345").is_err());
        assert!(validate_client_id("abcdefghijklmnopq").is_err());
        assert!(validate_client_id("").is_err());
        assert_eq!(masked("123456789012345678"), "…5678");
    }

    #[test]
    fn save_uses_config_home_with_0600() {
        let tmp = std::env::temp_dir().join(format!("ldrp-setup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let config = tmp.join("config");
        std::env::set_var("XDG_CONFIG_HOME", &config);
        let id = "123456789012345678";
        let path = save_client_id(id).unwrap();
        assert_eq!(path, config.join("linux-discord-rich-presence/client_id"));
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), id);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(config.join("linux-discord-rich-presence")).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(save_client_id("nope").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
