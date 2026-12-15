//! Pure application logic: no input or output happens here.

/// A signal the user can send to the selected process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Terminate,
    Kill,
    Suspend,
    Resume,
}

#[derive(Debug)]
pub struct ActionSpec {
    pub action: Action,
    pub key: char,
    pub signal: i32,
    pub signal_name: &'static str,
    pub label: &'static str,
    pub confirm: bool,
}

/// The one table that key handling, help, the confirm window and `control` read.
/// Row `i` describes the `Action` whose discriminant is `i`.
pub const ACTIONS: [ActionSpec; 4] = [
    ActionSpec {
        action: Action::Terminate,
        key: 'x',
        signal: libc::SIGTERM,
        signal_name: "SIGTERM",
        label: "종료 요청",
        confirm: true,
    },
    ActionSpec {
        action: Action::Kill,
        key: 'K',
        signal: libc::SIGKILL,
        signal_name: "SIGKILL",
        label: "강제 종료",
        confirm: true,
    },
    ActionSpec {
        action: Action::Suspend,
        key: 'z',
        signal: libc::SIGSTOP,
        signal_name: "SIGSTOP",
        label: "일시 정지",
        confirm: false,
    },
    ActionSpec {
        action: Action::Resume,
        key: 'c',
        signal: libc::SIGCONT,
        signal_name: "SIGCONT",
        label: "재개",
        confirm: false,
    },
];

const _: () = {
    let mut i = 0;
    while i < ACTIONS.len() {
        assert!(ACTIONS[i].action as usize == i, "ACTIONS rows must follow Action order");
        i += 1;
    }
};

impl Action {
    pub fn spec(self) -> &'static ActionSpec {
        &ACTIONS[self as usize]
    }
}

/// The process as it was when the key was pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    pub start_time: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub target: Target,
    pub action: Action,
}
