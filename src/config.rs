//! Reads Shortcuts.json in Spectacle's format: an array of
//! `{"shortcut_name": ..., "shortcut_key_binding": ...}` entries.

use crate::action::{self, ACTIONS, ActionSpec};
use crate::keys::{self, Binding, KeyError};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shortcut {
    pub binding: Binding,
    pub spec: &'static ActionSpec,
}

#[derive(Deserialize)]
struct Entry {
    shortcut_name: String,
    /// Spectacle leaves a cleared shortcut empty or null.
    #[serde(default)]
    shortcut_key_binding: Option<String>,
}

#[derive(Debug)]
pub enum ConfigError {
    Read(PathBuf, std::io::Error),
    Write(PathBuf, std::io::Error),
    Json(serde_json::Error),
    UnknownAction(String),
    RepeatedAction(&'static str),
    BadBinding(&'static str, KeyError),
    SharedBinding(&'static str, &'static str),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ConfigError::Read(path, e) => write!(f, "cannot read {}: {e}", path.display()),
            ConfigError::Write(path, e) => write!(f, "cannot write {}: {e}", path.display()),
            ConfigError::Json(e) => write!(f, "not a Spectacle shortcuts file: {e}"),
            ConfigError::UnknownAction(name) => write!(f, "unknown shortcut_name `{name}`"),
            ConfigError::RepeatedAction(name) => write!(f, "`{name}` appears twice"),
            ConfigError::BadBinding(name, e) => write!(f, "`{name}`: {e}"),
            ConfigError::SharedBinding(a, b) => write!(f, "`{a}` and `{b}` use the same keys"),
        }
    }
}

/// Where the shortcuts in use came from.
#[derive(Debug, PartialEq, Eq)]
pub enum Origin {
    File(PathBuf),
    ImportedFromSpectacle { from: PathBuf, to: PathBuf },
    Defaults,
}

pub fn parse(json: &str) -> Result<Vec<Shortcut>, ConfigError> {
    let entries: Vec<Entry> = serde_json::from_str(json).map_err(ConfigError::Json)?;
    let mut shortcuts: Vec<Shortcut> = Vec::new();
    let mut named: Vec<&'static str> = Vec::new();
    for entry in entries {
        let spec = action::by_config_name(&entry.shortcut_name)
            .ok_or_else(|| ConfigError::UnknownAction(entry.shortcut_name.clone()))?;
        if named.contains(&spec.config_name) {
            return Err(ConfigError::RepeatedAction(spec.config_name));
        }
        named.push(spec.config_name);
        let Some(text) = entry.shortcut_key_binding.filter(|t| !t.trim().is_empty()) else {
            continue;
        };
        let binding =
            keys::parse(&text).map_err(|e| ConfigError::BadBinding(spec.config_name, e))?;
        if let Some(other) = shortcuts.iter().find(|s| s.binding == binding) {
            return Err(ConfigError::SharedBinding(
                other.spec.config_name,
                spec.config_name,
            ));
        }
        shortcuts.push(Shortcut { binding, spec });
    }
    Ok(shortcuts)
}

/// Spectacle's default shortcuts.
pub fn defaults() -> Vec<Shortcut> {
    ACTIONS
        .iter()
        .map(|spec| Shortcut {
            binding: keys::parse(spec.default_binding).expect("default bindings parse"),
            spec,
        })
        .collect()
}

pub fn load_file(path: &Path) -> Result<Vec<Shortcut>, ConfigError> {
    let text =
        std::fs::read_to_string(path).map_err(|e| ConfigError::Read(path.to_path_buf(), e))?;
    parse(&text)
}

/// `jari`'s own file at `own`; when it is missing, a copy of Spectacle's file at
/// `spectacle` written to `own`; when both are missing, the defaults.
pub fn load_or_import(
    own: &Path,
    spectacle: &Path,
) -> Result<(Vec<Shortcut>, Origin), ConfigError> {
    if own.exists() {
        return Ok((load_file(own)?, Origin::File(own.to_path_buf())));
    }
    if !spectacle.exists() {
        return Ok((defaults(), Origin::Defaults));
    }
    let text = std::fs::read_to_string(spectacle)
        .map_err(|e| ConfigError::Read(spectacle.to_path_buf(), e))?;
    let shortcuts = parse(&text)?;
    let write = |e| ConfigError::Write(own.to_path_buf(), e);
    if let Some(dir) = own.parent() {
        std::fs::create_dir_all(dir).map_err(write)?;
    }
    std::fs::write(own, &text).map_err(write)?;
    let origin = Origin::ImportedFromSpectacle {
        from: spectacle.to_path_buf(),
        to: own.to_path_buf(),
    };
    Ok((shortcuts, origin))
}

/// `jari`'s and Spectacle's Shortcuts.json under the home directory `home`.
pub fn default_paths(home: &Path) -> (PathBuf, PathBuf) {
    let support = home.join("Library/Application Support");
    (
        support.join("jari/Shortcuts.json"),
        support.join("Spectacle/Shortcuts.json"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{Action, HistoryStep};
    use crate::geometry::Placement;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir =
                std::env::temp_dir().join(format!("jari-config-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const TWO: &str = r#"[
      { "shortcut_key_binding" : "alt+cmd+left", "shortcut_name" : "MoveToLeftHalf" },
      { "shortcut_key_binding" : "alt+shift+cmd+z", "shortcut_name" : "RedoLastMove" }
    ]"#;

    fn actions(shortcuts: &[Shortcut]) -> Vec<Action> {
        shortcuts.iter().map(|s| s.spec.action).collect()
    }

    #[test]
    fn parses_spectacle_entries() {
        let shortcuts = parse(TWO).unwrap();
        assert_eq!(
            actions(&shortcuts),
            [
                Action::Place(Placement::LeftHalf),
                Action::History(HistoryStep::Redo)
            ]
        );
        assert_eq!(shortcuts[0].binding, keys::parse("alt+cmd+left").unwrap());
    }

    #[test]
    fn empty_or_null_binding_leaves_the_action_unbound() {
        let json = r#"[
          { "shortcut_key_binding" : "", "shortcut_name" : "MoveToLeftHalf" },
          { "shortcut_key_binding" : null, "shortcut_name" : "MoveToRightHalf" },
          { "shortcut_name" : "MoveToCenter" },
          { "shortcut_key_binding" : "alt+cmd+f", "shortcut_name" : "MoveToFullscreen" }
        ]"#;
        assert_eq!(
            actions(&parse(json).unwrap()),
            [Action::Place(Placement::Fullscreen)]
        );
    }

    #[test]
    fn rejects_unknown_names_bad_keys_and_shared_keys() {
        let unknown = r#"[{ "shortcut_key_binding" : "alt+cmd+left", "shortcut_name" : "Fly" }]"#;
        assert!(matches!(parse(unknown), Err(ConfigError::UnknownAction(n)) if n == "Fly"));

        let bad =
            r#"[{ "shortcut_key_binding" : "alt+cmd+nope", "shortcut_name" : "MoveToCenter" }]"#;
        assert!(matches!(
            parse(bad),
            Err(ConfigError::BadBinding(
                "MoveToCenter",
                KeyError::UnknownName(_)
            ))
        ));

        let shared = r#"[
          { "shortcut_key_binding" : "alt+cmd+c", "shortcut_name" : "MoveToCenter" },
          { "shortcut_key_binding" : "cmd+alt+c", "shortcut_name" : "MoveToFullscreen" }
        ]"#;
        assert!(matches!(
            parse(shared),
            Err(ConfigError::SharedBinding(
                "MoveToCenter",
                "MoveToFullscreen"
            ))
        ));

        let twice = r#"[
          { "shortcut_key_binding" : "alt+cmd+c", "shortcut_name" : "MoveToCenter" },
          { "shortcut_key_binding" : "alt+cmd+x", "shortcut_name" : "MoveToCenter" }
        ]"#;
        assert!(matches!(
            parse(twice),
            Err(ConfigError::RepeatedAction("MoveToCenter"))
        ));

        assert!(matches!(parse("{}"), Err(ConfigError::Json(_))));
    }

    #[test]
    fn defaults_bind_all_18_actions_to_distinct_keys() {
        let shortcuts = defaults();
        assert_eq!(shortcuts.len(), 18);
        for (i, a) in shortcuts.iter().enumerate() {
            for b in &shortcuts[i + 1..] {
                assert_ne!(a.binding, b.binding);
            }
        }
        assert_eq!(
            shortcuts
                .iter()
                .find(|s| s.spec.config_name == "UndoLastMove")
                .unwrap()
                .binding
                .to_string(),
            "alt+cmd+z"
        );
    }

    #[test]
    fn own_file_wins_and_spectacle_is_not_read() {
        let dir = TempDir::new("own");
        let own = dir.0.join("jari/Shortcuts.json");
        let spectacle = dir.0.join("Spectacle/Shortcuts.json");
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(&own, TWO).unwrap();
        std::fs::create_dir_all(spectacle.parent().unwrap()).unwrap();
        std::fs::write(&spectacle, "not json").unwrap();

        let (shortcuts, origin) = load_or_import(&own, &spectacle).unwrap();
        assert_eq!(shortcuts.len(), 2);
        assert_eq!(origin, Origin::File(own));
    }

    #[test]
    fn missing_own_file_is_imported_from_spectacle_unchanged() {
        let dir = TempDir::new("import");
        let own = dir.0.join("jari/Shortcuts.json");
        let spectacle = dir.0.join("Spectacle/Shortcuts.json");
        std::fs::create_dir_all(spectacle.parent().unwrap()).unwrap();
        std::fs::write(&spectacle, TWO).unwrap();

        let (shortcuts, origin) = load_or_import(&own, &spectacle).unwrap();
        assert_eq!(shortcuts.len(), 2);
        assert_eq!(
            origin,
            Origin::ImportedFromSpectacle {
                from: spectacle.clone(),
                to: own.clone()
            }
        );
        assert_eq!(std::fs::read_to_string(&own).unwrap(), TWO);
        assert_eq!(std::fs::read_to_string(&spectacle).unwrap(), TWO);

        let (_, second) = load_or_import(&own, &spectacle).unwrap();
        assert_eq!(second, Origin::File(own));
    }

    #[test]
    fn invalid_spectacle_file_is_not_imported() {
        let dir = TempDir::new("invalid");
        let own = dir.0.join("jari/Shortcuts.json");
        let spectacle = dir.0.join("Spectacle/Shortcuts.json");
        std::fs::create_dir_all(spectacle.parent().unwrap()).unwrap();
        std::fs::write(&spectacle, "[1]").unwrap();

        assert!(matches!(
            load_or_import(&own, &spectacle),
            Err(ConfigError::Json(_))
        ));
        assert!(!own.exists());
    }

    #[test]
    fn neither_file_means_defaults_and_nothing_is_written() {
        let dir = TempDir::new("defaults");
        let own = dir.0.join("jari/Shortcuts.json");
        let spectacle = dir.0.join("Spectacle/Shortcuts.json");

        let (shortcuts, origin) = load_or_import(&own, &spectacle).unwrap();
        assert_eq!(shortcuts, defaults());
        assert_eq!(origin, Origin::Defaults);
        assert!(!own.exists());
    }

    #[test]
    fn missing_explicit_file_is_an_error() {
        let dir = TempDir::new("explicit");
        assert!(matches!(
            load_file(&dir.0.join("none.json")),
            Err(ConfigError::Read(..))
        ));
    }

    #[test]
    fn default_paths_sit_under_application_support() {
        let (own, spectacle) = default_paths(Path::new("/Users/u"));
        assert_eq!(
            own,
            Path::new("/Users/u/Library/Application Support/jari/Shortcuts.json")
        );
        assert_eq!(
            spectacle,
            Path::new("/Users/u/Library/Application Support/Spectacle/Shortcuts.json")
        );
    }
}
