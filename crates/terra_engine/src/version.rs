//! Versions recorded in bench reports.

/// The Bevy release this workspace is pinned to. A test checks it against
/// `Cargo.lock`, so it cannot drift from what is actually built.
pub const BEVY_VERSION: &str = "0.20.1";

/// The wgpu release Bevy uses.
pub const WGPU_VERSION: &str = "30.0.2";

#[cfg(test)]
mod tests {
    use super::*;

    fn locked_version(lock: &str, name: &str) -> Option<String> {
        let mut lines = lock.lines();
        while let Some(line) = lines.next() {
            if line == format!("name = \"{name}\"") {
                let version = lines.next()?;
                return Some(
                    version
                        .trim_start_matches("version = \"")
                        .trim_end_matches('"')
                        .to_string(),
                );
            }
        }
        None
    }

    #[test]
    fn versions_match_the_lockfile() {
        let lock =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
                .unwrap();
        assert_eq!(locked_version(&lock, "bevy").as_deref(), Some(BEVY_VERSION));
        assert_eq!(locked_version(&lock, "wgpu").as_deref(), Some(WGPU_VERSION));
    }
}
