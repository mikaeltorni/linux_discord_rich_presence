//! Guard test: the repository must never contain a Discord client id (or any
//! 15+ digit number). `setup` writes the id only to the user config outside
//! the repo; this test fails if one is ever committed.

use std::fs;
use std::path::{Path, PathBuf};

/// Collect scannable text files under a root, skipping VCS/build dirs and
/// files that legitimately contain long hex/digit strings.
///
/// Parameters: dir - root directory; out - accumulator for file paths.
/// Returns: None.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if matches!(name.as_str(), ".git" | "target" | "tmp" | ".log" | "__pycache__") {
                continue;
            }
            collect(&path, out);
        } else if name == "Cargo.lock" || path.ends_with(".installer-support/manifest.json") {
            continue; // hex checksums may contain long digit runs by chance
        } else {
            out.push(path);
        }
    }
}

/// Digit runs used only by tests as obviously synthetic ids (sequential or
/// all-zero); a real Discord client id never equals these.
const KNOWN_SYNTHETIC_IDS: [&str; 2] = ["123456789012345678", "000000000000000000"];

#[test]
fn repo_contains_no_client_id_like_secrets() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect(&root, &mut files);
    assert!(!files.is_empty(), "scan found no files under {root:?}");
    for file in &files {
        let Ok(text) = fs::read_to_string(file) else { continue };
        let mut run = String::new();
        let mut check_run = |run: &str, file: &Path| {
            if run.len() >= 15 {
                assert!(
                    KNOWN_SYNTHETIC_IDS.contains(&run),
                    "possible client id ({run}) in {} — never commit it; use `setup` instead",
                    file.display()
                );
            }
        };
        for c in text.chars() {
            if c.is_ascii_digit() {
                run.push(c);
            } else {
                check_run(&run, file);
                run.clear();
            }
        }
        check_run(&run, file);
    }
}

#[test]
fn gitignore_protects_client_id_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.lines().any(|l| l.trim() == "client_id"), ".gitignore must list client_id");
}
