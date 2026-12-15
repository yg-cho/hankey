//! Pure application logic: no input or output happens here.

use std::cmp::Ordering;

use crate::collect::{Proc, Snapshot};
use crate::control::{self, ControlError};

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

/// Keyboard input, already translated from the terminal library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Esc,
    Backspace,
    CtrlC,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Filter,
    Confirm(Request),
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Quit,
    Apply(Request),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Cpu,
    Mem,
    Pid,
    Name,
}

impl SortKey {
    fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Mem,
            Self::Mem => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::Cpu,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Mem => "메모리",
            Self::Pid => "PID",
            Self::Name => "이름",
        }
    }
}

#[derive(Debug, Clone)]
pub struct App {
    pub mode: Mode,
    pub filter: String,
    pub sort: SortKey,
    /// Flips the sort key's natural direction (usage biggest first, ids smallest first).
    pub reverse: bool,
    pub show_unreadable: bool,
    /// The pid the user moved to, followed across refreshes and re-sorts.
    /// `None` until the first move: the top row is current.
    pub selected: Option<u32>,
    /// First visible table row.
    pub scroll: usize,
    /// Visible table rows. The caller sets it from the screen size.
    pub page: usize,
    /// Last control result, shown until the next key.
    pub status: Option<String>,
    /// Row of `selected` at the last sync: where the selection lands if that process goes away.
    row: usize,
    self_pid: u32,
}

impl App {
    pub fn new(self_pid: u32) -> Self {
        Self {
            mode: Mode::Browse,
            filter: String::new(),
            sort: SortKey::Cpu,
            reverse: false,
            show_unreadable: false,
            selected: None,
            scroll: 0,
            page: 1,
            status: None,
            row: 0,
            self_pid,
        }
    }

    pub fn descending(&self) -> bool {
        matches!(self.sort, SortKey::Cpu | SortKey::Mem) != self.reverse
    }

    /// The selected pid, or the top row's while nothing is selected.
    pub fn current(&self, rows: &[&Proc]) -> Option<u32> {
        self.selected.or_else(|| rows.first().map(|p| p.pid))
    }

    /// Re-points the selection after the rows changed: same pid if still listed,
    /// otherwise the process now at the same row. Keeps the selection on screen.
    pub fn sync(&mut self, snap: &Snapshot) {
        let rows = rows(self, snap);
        let Some(last) = rows.len().checked_sub(1) else {
            self.selected = None;
            self.row = 0;
            self.scroll = 0;
            return;
        };
        let row = match self.selected {
            None => 0,
            Some(pid) => rows.iter().position(|p| p.pid == pid).unwrap_or(self.row.min(last)),
        };
        self.row = row;
        if self.selected.is_some() {
            self.selected = Some(rows[row].pid);
        }
        let page = self.page.max(1);
        self.scroll = self.scroll.clamp(row.saturating_sub(page - 1), row).min(rows.len().saturating_sub(page));
    }

    pub fn on_applied(&mut self, req: &Request, result: Result<(), ControlError>) {
        self.status = Some(match result {
            Ok(()) => format!("{}({}) {} 완료", req.target.name, req.target.pid, req.action.spec().label),
            Err(e) => e.to_string(),
        });
    }
}

pub fn update(app: &mut App, key: Key, snap: &Snapshot) -> Option<Effect> {
    if key == Key::CtrlC {
        return Some(Effect::Quit);
    }
    app.status = None;
    let effect = match std::mem::replace(&mut app.mode, Mode::Browse) {
        Mode::Browse => browse(app, key, snap),
        Mode::Filter => {
            filter_input(app, key, snap);
            None
        }
        Mode::Confirm(req) if key == Key::Char('y') => Some(Effect::Apply(req)),
        Mode::Confirm(_) => {
            app.status = Some("취소했습니다".to_string());
            None
        }
        Mode::Help => None,
    };
    app.sync(snap);
    effect
}

/// Filtered and sorted process rows. Unreadable processes always sort last.
pub fn rows<'a>(app: &App, snap: &'a Snapshot) -> Vec<&'a Proc> {
    let needle = app.filter.to_lowercase();
    let mut rows: Vec<&Proc> = snap
        .procs
        .iter()
        .filter(|p| app.show_unreadable || p.detail.is_some())
        .filter(|p| {
            needle.is_empty() || p.name.to_lowercase().contains(&needle) || p.pid.to_string() == needle
        })
        .collect();
    rows.sort_by(|a, b| compare(app, a, b));
    rows
}

fn compare(app: &App, a: &Proc, b: &Proc) -> Ordering {
    let unreadable = |p: &Proc| p.detail.is_none();
    unreadable(a)
        .cmp(&unreadable(b))
        .then_with(|| {
            let natural = match (app.sort, &a.detail, &b.detail) {
                (SortKey::Cpu, Some(x), Some(y)) => y.cpu.total_cmp(&x.cpu),
                (SortKey::Mem, Some(x), Some(y)) => y.mem.cmp(&x.mem),
                (SortKey::Name, ..) => lowercase(&a.name).cmp(lowercase(&b.name)),
                _ => a.pid.cmp(&b.pid),
            };
            if app.reverse { natural.reverse() } else { natural }
        })
        .then(a.pid.cmp(&b.pid))
}

fn lowercase(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase)
}

fn browse(app: &mut App, key: Key, snap: &Snapshot) -> Option<Effect> {
    if let Key::Char(c) = key
        && let Some(spec) = ACTIONS.iter().find(|s| s.key == c)
    {
        return request(app, spec, snap);
    }
    match key {
        Key::Char('q') => return Some(Effect::Quit),
        Key::Char('/') => app.mode = Mode::Filter,
        Key::Char('?') => app.mode = Mode::Help,
        Key::Char('s') => {
            app.sort = app.sort.next();
            app.reverse = false;
        }
        Key::Char('r') => app.reverse = !app.reverse,
        Key::Char('a') => app.show_unreadable = !app.show_unreadable,
        Key::Esc => app.filter.clear(),
        _ => move_selection(app, key, snap),
    }
    None
}

fn filter_input(app: &mut App, key: Key, snap: &Snapshot) {
    match key {
        Key::Enter => return,
        Key::Esc => {
            app.filter.clear();
            return;
        }
        Key::Backspace => {
            app.filter.pop();
        }
        Key::Char(c) => app.filter.push(c),
        _ => move_selection(app, key, snap),
    }
    app.mode = Mode::Filter;
}

fn move_selection(app: &mut App, key: Key, snap: &Snapshot) {
    let rows = rows(app, snap);
    let Some(last) = rows.len().checked_sub(1) else { return };
    let row = app.selected.and_then(|pid| rows.iter().position(|p| p.pid == pid)).unwrap_or(0);
    let page = app.page.max(1);
    let row = match key {
        Key::Up | Key::Char('k') => row.saturating_sub(1),
        Key::Down | Key::Char('j') => (row + 1).min(last),
        Key::PageUp => row.saturating_sub(page),
        Key::PageDown => (row + page).min(last),
        Key::Home | Key::Char('g') => 0,
        Key::End | Key::Char('G') => last,
        _ => return,
    };
    app.selected = Some(rows[row].pid);
}

/// Before the first move the top row changes with every refresh, so the key
/// pins it and always asks, whatever the action's `confirm` flag says.
fn request(app: &mut App, spec: &ActionSpec, snap: &Snapshot) -> Option<Effect> {
    let unmoved = app.selected.is_none();
    let pid = app.current(&rows(app, snap))?;
    app.selected = Some(pid);
    let proc = snap.procs.iter().find(|p| p.pid == pid)?;
    match target_for(app.self_pid, proc, spec.action, snap) {
        Err(e) => {
            app.status = Some(e.to_string());
            None
        }
        Ok(target) => {
            let req = Request { target, action: spec.action };
            if spec.confirm || unmoved {
                app.mode = Mode::Confirm(req);
                None
            } else {
                Some(Effect::Apply(req))
            }
        }
    }
}

/// Refusals decided at key time. `control::apply` repeats the pid rule and adds
/// the start-time check right before sending.
fn target_for(self_pid: u32, proc: &Proc, action: Action, snap: &Snapshot) -> Result<Target, ControlError> {
    control::check_pid(proc.pid, self_pid)?;
    let detail = proc.detail.as_ref().ok_or(ControlError::Unreadable)?;
    if action == Action::Suspend && is_ancestor(snap, self_pid, proc.pid) {
        return Err(ControlError::Ancestor);
    }
    Ok(Target { pid: proc.pid, start_time: detail.start_time, name: proc.name.clone() })
}

fn is_ancestor(snap: &Snapshot, self_pid: u32, pid: u32) -> bool {
    let parent_of = |child: u32| {
        snap.procs.iter().find(|p| p.pid == child).and_then(|p| p.detail.as_ref()?.parent)
    };
    let mut current = parent_of(self_pid);
    // The step bound stops a parent cycle in bad data.
    for _ in 0..snap.procs.len() {
        match current {
            Some(p) if p == pid => return true,
            Some(p) => current = parent_of(p),
            None => return false,
        }
    }
    false
}
