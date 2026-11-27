//! Locating the workspace: assets, bench scenarios, and results.

use std::path::{Path, PathBuf};

/// Environment variable that overrides workspace discovery.
pub const ROOT_ENV: &str = "TERRAFORMIA_ROOT";

/// The workspace root: the directory holding `assets/worlds/`.
///
/// Uses `TERRAFORMIA_ROOT` if set, then searches upward from the current
/// directory, then falls back to the source tree this binary was built from.
pub fn workspace_root() -> PathBuf {
    if let Some(root) = std::env::var_os(ROOT_ENV) {
        return PathBuf::from(root);
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = find_root_from(&cwd)
    {
        return found;
    }
    let built_from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    built_from.canonicalize().unwrap_or(built_from)
}

fn find_root_from(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("assets/worlds").is_dir() && dir.join("Cargo.toml").is_file())
        .map(Path::to_path_buf)
}

pub fn assets_dir(root: &Path) -> PathBuf {
    root.join("assets")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_workspace_from_a_crate_directory() {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = find_root_from(crate_dir).expect("workspace root");
        assert!(root.join("assets/worlds").is_dir());
        assert!(root.join("docs/ROADMAP.md").is_file());
    }
}
