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

/// Menu groups, in menu order; the menu puts a separator between two groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Whole,
    Halves,
    Quarters,
    Displays,
    Thirds,
    Size,
    History,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ActionSpec {
    pub action: Action,
    pub config_name: &'static str,
    pub cli_name: &'static str,
    pub default_binding: &'static str,
    pub group: Group,
    pub label: &'static str,
}

const fn spec(
    action: Action,
    config_name: &'static str,
    cli_name: &'static str,
    default_binding: &'static str,
    group: Group,
    label: &'static str,
) -> ActionSpec {
    ActionSpec {
        action,
        config_name,
        cli_name,
        default_binding,
        group,
        label,
    }
}

use Action::{History, MoveToDisplay, Place};
use Group::{Displays, Halves, Quarters, Size, Thirds, Whole};

/// In menu order.
#[rustfmt::skip]
pub const ACTIONS: [ActionSpec; 18] = [
    spec(Place(Placement::Center), "MoveToCenter", "center", "alt+cmd+c", Whole, "가운데"),
    spec(Place(Placement::Fullscreen), "MoveToFullscreen", "fullscreen", "alt+cmd+f", Whole, "전체"),
    spec(Place(Placement::LeftHalf), "MoveToLeftHalf", "left-half", "alt+cmd+left", Halves, "왼쪽 절반"),
    spec(Place(Placement::RightHalf), "MoveToRightHalf", "right-half", "alt+cmd+right", Halves, "오른쪽 절반"),
    spec(Place(Placement::TopHalf), "MoveToTopHalf", "top-half", "alt+cmd+up", Halves, "위 절반"),
    spec(Place(Placement::BottomHalf), "MoveToBottomHalf", "bottom-half", "alt+cmd+down", Halves, "아래 절반"),
    spec(Place(Placement::UpperLeft), "MoveToUpperLeft", "upper-left", "ctrl+cmd+left", Quarters, "왼쪽 위"),
    spec(Place(Placement::LowerLeft), "MoveToLowerLeft", "lower-left", "ctrl+shift+cmd+left", Quarters, "왼쪽 아래"),
    spec(Place(Placement::UpperRight), "MoveToUpperRight", "upper-right", "ctrl+cmd+right", Quarters, "오른쪽 위"),
    spec(Place(Placement::LowerRight), "MoveToLowerRight", "lower-right", "ctrl+shift+cmd+right", Quarters, "오른쪽 아래"),
    spec(MoveToDisplay(Direction::Next), "MoveToNextDisplay", "next-display", "ctrl+alt+cmd+right", Displays, "다음 디스플레이"),
    spec(MoveToDisplay(Direction::Previous), "MoveToPreviousDisplay", "previous-display", "ctrl+alt+cmd+left", Displays, "이전 디스플레이"),
    spec(Place(Placement::NextThird), "MoveToNextThird", "next-third", "ctrl+alt+right", Thirds, "다음 3등분"),
    spec(Place(Placement::PreviousThird), "MoveToPreviousThird", "previous-third", "ctrl+alt+left", Thirds, "이전 3등분"),
    spec(Place(Placement::Larger), "MakeLarger", "larger", "ctrl+alt+shift+right", Size, "크게"),
    spec(Place(Placement::Smaller), "MakeSmaller", "smaller", "ctrl+alt+shift+left", Size, "작게"),
    spec(History(HistoryStep::Undo), "UndoLastMove", "undo", "alt+cmd+z", Group::History, "되돌리기"),
    spec(History(HistoryStep::Redo), "RedoLastMove", "redo", "alt+shift+cmd+z", Group::History, "다시 실행"),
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
    fn each_group_is_one_run_in_spectacle_menu_order() {
        let mut runs: Vec<Group> = Vec::new();
        for spec in &ACTIONS {
            if runs.last() != Some(&spec.group) {
                runs.push(spec.group);
            }
        }
        assert_eq!(
            runs,
            [
                Whole,
                Halves,
                Quarters,
                Displays,
                Thirds,
                Size,
                Group::History
            ]
        );
    }

    #[test]
    fn labels_are_distinct_korean_names() {
        for (i, a) in ACTIONS.iter().enumerate() {
            assert!(!a.label.is_empty() && !a.label.is_ascii());
            for b in &ACTIONS[i + 1..] {
                assert_ne!(a.label, b.label);
            }
        }
    }

    #[test]
    fn unknown_names_find_nothing() {
        assert!(by_config_name("left-half").is_none());
        assert!(by_cli_name("MoveToLeftHalf").is_none());
    }
}
