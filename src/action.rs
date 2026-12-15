//! The 18 actions: one table holds each action's config name, command name and default
//! key binding, and config parsing, the `do` command and hotkey registration all read it.

use crate::geometry::{Direction, Placement};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStep {
    Undo,
    Redo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Place(Placement),
    MoveToDisplay(Direction),
    History(HistoryStep),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ActionSpec {
    pub action: Action,
    /// `shortcut_name` in Shortcuts.json.
    pub config_name: &'static str,
    /// Argument of `jari do`.
    pub cli_name: &'static str,
    pub default_binding: &'static str,
}

const fn spec(
    action: Action,
    config_name: &'static str,
    cli_name: &'static str,
    default_binding: &'static str,
) -> ActionSpec {
    ActionSpec {
        action,
        config_name,
        cli_name,
        default_binding,
    }
}

use Action::{History, MoveToDisplay, Place};

#[rustfmt::skip]
pub const ACTIONS: [ActionSpec; 18] = [
    spec(Place(Placement::LeftHalf), "MoveToLeftHalf", "left-half", "alt+cmd+left"),
    spec(Place(Placement::RightHalf), "MoveToRightHalf", "right-half", "alt+cmd+right"),
    spec(Place(Placement::TopHalf), "MoveToTopHalf", "top-half", "alt+cmd+up"),
    spec(Place(Placement::BottomHalf), "MoveToBottomHalf", "bottom-half", "alt+cmd+down"),
    spec(Place(Placement::UpperLeft), "MoveToUpperLeft", "upper-left", "ctrl+cmd+left"),
    spec(Place(Placement::UpperRight), "MoveToUpperRight", "upper-right", "ctrl+cmd+right"),
    spec(Place(Placement::LowerLeft), "MoveToLowerLeft", "lower-left", "ctrl+shift+cmd+left"),
    spec(Place(Placement::LowerRight), "MoveToLowerRight", "lower-right", "ctrl+shift+cmd+right"),
    spec(Place(Placement::NextThird), "MoveToNextThird", "next-third", "ctrl+alt+right"),
    spec(Place(Placement::PreviousThird), "MoveToPreviousThird", "previous-third", "ctrl+alt+left"),
    spec(Place(Placement::Fullscreen), "MoveToFullscreen", "fullscreen", "alt+cmd+f"),
    spec(Place(Placement::Center), "MoveToCenter", "center", "alt+cmd+c"),
    spec(MoveToDisplay(Direction::Next), "MoveToNextDisplay", "next-display", "ctrl+alt+cmd+right"),
    spec(MoveToDisplay(Direction::Previous), "MoveToPreviousDisplay", "previous-display", "ctrl+alt+cmd+left"),
    spec(Place(Placement::Larger), "MakeLarger", "larger", "ctrl+alt+shift+right"),
    spec(Place(Placement::Smaller), "MakeSmaller", "smaller", "ctrl+alt+shift+left"),
    spec(History(HistoryStep::Undo), "UndoLastMove", "undo", "alt+cmd+z"),
    spec(History(HistoryStep::Redo), "RedoLastMove", "redo", "alt+shift+cmd+z"),
];

pub fn by_config_name(name: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|a| a.config_name == name)
}

pub fn by_cli_name(name: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|a| a.cli_name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_finds_its_own_action() {
        for spec in &ACTIONS {
            assert_eq!(
                by_config_name(spec.config_name).unwrap().action,
                spec.action
            );
            assert_eq!(by_cli_name(spec.cli_name).unwrap().action, spec.action);
        }
    }

    #[test]
    fn actions_are_distinct() {
        for (i, a) in ACTIONS.iter().enumerate() {
            for b in &ACTIONS[i + 1..] {
                assert_ne!(a.action, b.action);
            }
        }
    }

    #[test]
    fn unknown_names_find_nothing() {
        assert!(by_config_name("left-half").is_none());
        assert!(by_cli_name("MoveToLeftHalf").is_none());
    }
}
