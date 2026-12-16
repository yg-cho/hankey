use salpi::app::{
    Action, App, Effect, Key, Mode, Request, Selection, SortKey, Target, rows, update,
};
use salpi::collect::{Proc, ProcDetail, RunState, Snapshot};
use salpi::control::ControlError;

const SELF: u32 = 500;
const SHELL: u32 = 400;
const TERMINAL: u32 = 300;

fn readable(pid: u32, name: &str, cpu: f32, mem: u64, parent: u32) -> Proc {
    Proc {
        pid,
        name: name.to_string(),
        readable: Some(ProcDetail {
            parent: Some(parent),
            user: "me".to_string(),
            cpu,
            mem,
            state: RunState::Run,
            start_time: 1_000 + pid as u64,
        }),
    }
}

fn unreadable(pid: u32, name: &str) -> Proc {
    Proc {
        pid,
        name: name.to_string(),
        readable: None,
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        procs: vec![
            readable(1, "launchd", 0.5, 30, 0),
            readable(TERMINAL, "Terminal", 3.0, 300, 1),
            readable(SHELL, "zsh", 0.0, 10, TERMINAL),
            readable(SELF, "salpi", 1.0, 5, SHELL),
            readable(42, "Safari", 50.0, 900, 1),
            readable(420, "sleep", 0.0, 1, 1),
            readable(77, "mds", 20.0, 100, 1),
            unreadable(88, "WindowServer"),
            unreadable(9, "kernel_task"),
        ],
        ..Snapshot::default()
    }
}

fn app_on(snap: &Snapshot) -> App {
    let mut app = App::new(SELF);
    app.page = 3;
    app.sync(snap);
    app
}

fn pids(app: &App, snap: &Snapshot) -> Vec<u32> {
    rows(app, snap).iter().map(|p| p.pid).collect()
}

fn press(app: &mut App, snap: &Snapshot, keys: &[Key]) -> Option<Effect> {
    let mut last = None;
    for &key in keys {
        last = update(app, key, snap);
    }
    last
}

fn type_text(app: &mut App, snap: &Snapshot, text: &str) {
    for c in text.chars() {
        update(app, Key::Char(c), snap);
    }
}

fn select(app: &mut App, snap: &Snapshot, pid: u32) {
    app.selection = Selection::Pid(pid);
    app.sync(snap);
}

fn target(pid: u32, name: &str) -> Target {
    Target {
        pid,
        start_time: 1_000 + pid as u64,
        name: name.to_string(),
    }
}

#[test]
fn default_order_is_cpu_descending_with_unreadable_hidden() {
    let snap = snapshot();
    let app = app_on(&snap);
    assert_eq!(
        pids(&app, &snap),
        vec![42, 77, TERMINAL, SELF, 1, SHELL, 420]
    );
    assert_eq!(app.selection, Selection::Top);
    assert_eq!(app.current(&rows(&app, &snap)), Some(42));
}

#[test]
fn top_row_stays_current_until_the_user_moves() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    let mut next = snapshot();
    for p in &mut next.procs {
        if p.pid == 420 {
            p.readable.as_mut().unwrap().cpu = 99.0;
        }
    }
    app.sync(&next);
    assert_eq!(app.current(&rows(&app, &next)), Some(420));
    assert_eq!(app.scroll, 0);

    update(&mut app, Key::Down, &next);
    assert_eq!(app.selection, Selection::Pid(42));
    app.sync(&snap);
    assert_eq!(app.selection, Selection::Pid(42));
}

#[test]
fn sort_key_cycles_cpu_mem_pid_name() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('s'), &snap);
    assert_eq!(app.sort, SortKey::Mem);
    assert_eq!(
        pids(&app, &snap),
        vec![42, TERMINAL, 77, 1, SHELL, SELF, 420]
    );
    update(&mut app, Key::Char('s'), &snap);
    assert_eq!(app.sort, SortKey::Pid);
    assert_eq!(
        pids(&app, &snap),
        vec![1, 42, 77, TERMINAL, SHELL, 420, SELF]
    );
    update(&mut app, Key::Char('s'), &snap);
    assert_eq!(app.sort, SortKey::Name);
    assert_eq!(
        pids(&app, &snap),
        vec![1, 77, 42, SELF, 420, TERMINAL, SHELL]
    );
    update(&mut app, Key::Char('s'), &snap);
    assert_eq!(app.sort, SortKey::Cpu);
}

#[test]
fn reverse_flips_direction() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    assert!(app.descending());
    update(&mut app, Key::Char('r'), &snap);
    assert!(!app.descending());
    assert_eq!(
        pids(&app, &snap),
        vec![SHELL, 420, 1, SELF, TERMINAL, 77, 42]
    );
}

#[test]
fn unreadable_processes_toggle_and_always_sort_last() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('a'), &snap);
    assert!(app.show_unreadable);
    let all = pids(&app, &snap);
    assert_eq!(all.len(), 9);
    assert_eq!(&all[7..], &[9, 88]);

    update(&mut app, Key::Char('r'), &snap);
    let reversed = pids(&app, &snap);
    assert!(reversed[..7].iter().all(|&p| p != 9 && p != 88));
    assert!(reversed[7..].contains(&9) && reversed[7..].contains(&88));

    update(&mut app, Key::Char('a'), &snap);
    assert_eq!(pids(&app, &snap).len(), 7);
}

#[test]
fn filter_matches_name_ignoring_case_or_exact_pid() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('/'), &snap);
    assert_eq!(app.mode, Mode::Filter);
    type_text(&mut app, &snap, "SAF");
    assert_eq!(pids(&app, &snap), vec![42]);

    update(&mut app, Key::Esc, &snap);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.filter, "");

    update(&mut app, Key::Char('/'), &snap);
    type_text(&mut app, &snap, "42");
    assert_eq!(pids(&app, &snap), vec![42]);
    update(&mut app, Key::Backspace, &snap);
    assert_eq!(app.filter, "4");
    update(&mut app, Key::Enter, &snap);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.filter, "4");
}

#[test]
fn filter_keys_are_text_not_commands() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('/'), &snap);
    let effect = press(
        &mut app,
        &snap,
        &[Key::Char('q'), Key::Char('x'), Key::Char('K')],
    );
    assert_eq!(effect, None);
    assert_eq!(app.mode, Mode::Filter);
    assert_eq!(app.filter, "qxK");
}

#[test]
fn quit_keys() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    assert_eq!(update(&mut app, Key::Char('q'), &snap), Some(Effect::Quit));
    update(&mut app, Key::Char('/'), &snap);
    assert_eq!(update(&mut app, Key::CtrlC, &snap), Some(Effect::Quit));
}

#[test]
fn help_opens_and_any_key_closes() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('?'), &snap);
    assert_eq!(app.mode, Mode::Help);
    assert_eq!(update(&mut app, Key::Char('q'), &snap), None);
    assert_eq!(app.mode, Mode::Browse);
}

#[test]
fn terminate_and_kill_wait_for_y() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 420);

    assert_eq!(update(&mut app, Key::Char('x'), &snap), None);
    let terminate = Request {
        target: target(420, "sleep"),
        action: Action::Terminate,
    };
    assert_eq!(app.mode, Mode::Confirm(terminate.clone()));
    assert_eq!(
        update(&mut app, Key::Char('y'), &snap),
        Some(Effect::Apply(terminate))
    );
    assert_eq!(app.mode, Mode::Browse);

    update(&mut app, Key::Char('K'), &snap);
    let kill = Request {
        target: target(420, "sleep"),
        action: Action::Kill,
    };
    assert_eq!(app.mode, Mode::Confirm(kill.clone()));
    assert_eq!(
        update(&mut app, Key::Char('y'), &snap),
        Some(Effect::Apply(kill))
    );
}

#[test]
fn any_key_but_y_cancels_confirm() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 420);
    for key in [Key::Char('n'), Key::Char('Y'), Key::Enter, Key::Esc] {
        update(&mut app, Key::Char('x'), &snap);
        assert_eq!(update(&mut app, key, &snap), None);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.status.as_deref(), Some("취소했습니다"));
    }
}

#[test]
fn suspend_and_resume_apply_without_confirm() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 420);
    assert_eq!(
        update(&mut app, Key::Char('z'), &snap),
        Some(Effect::Apply(Request {
            target: target(420, "sleep"),
            action: Action::Suspend
        }))
    );
    assert_eq!(
        update(&mut app, Key::Char('c'), &snap),
        Some(Effect::Apply(Request {
            target: target(420, "sleep"),
            action: Action::Resume
        }))
    );
    assert_eq!(app.mode, Mode::Browse);
}

#[test]
fn unmoved_selection_confirms_every_action_and_pins_the_top_row() {
    let snap = snapshot();
    for action in [
        Action::Terminate,
        Action::Kill,
        Action::Suspend,
        Action::Resume,
    ] {
        let mut app = app_on(&snap);
        assert_eq!(update(&mut app, Key::Char(action.spec().key), &snap), None);
        assert_eq!(
            app.mode,
            Mode::Confirm(Request {
                target: target(42, "Safari"),
                action
            })
        );
        assert_eq!(app.selection, Selection::Pid(42));
    }
}

#[test]
fn confirm_from_unmoved_selection_applies_to_the_pinned_pid_after_resort() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    assert_eq!(update(&mut app, Key::Char('z'), &snap), None);

    let mut next = snapshot();
    for p in &mut next.procs {
        if p.pid == 420 {
            p.readable.as_mut().unwrap().cpu = 99.0;
        }
    }
    app.sync(&next);
    assert_eq!(pids(&app, &next)[0], 420);
    assert_eq!(
        update(&mut app, Key::Char('y'), &next),
        Some(Effect::Apply(Request {
            target: target(42, "Safari"),
            action: Action::Suspend
        }))
    );
    assert_eq!(app.selection, Selection::Pid(42));
}

#[test]
fn unreadable_process_is_refused() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('a'), &snap);
    select(&mut app, &snap, 88);
    for key in ['x', 'K', 'z', 'c'] {
        assert_eq!(update(&mut app, Key::Char(key), &snap), None);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.status, Some(ControlError::Unreadable.to_string()));
    }
}

#[test]
fn pid_one_and_self_are_refused() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 1);
    assert_eq!(update(&mut app, Key::Char('K'), &snap), None);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.status, Some(ControlError::Protected.to_string()));

    select(&mut app, &snap, SELF);
    assert_eq!(update(&mut app, Key::Char('z'), &snap), None);
    assert_eq!(app.status, Some(ControlError::Myself.to_string()));
}

#[test]
fn ancestors_refuse_suspend_only() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    for ancestor in [SHELL, TERMINAL] {
        select(&mut app, &snap, ancestor);
        assert_eq!(update(&mut app, Key::Char('z'), &snap), None);
        assert_eq!(app.status, Some(ControlError::Ancestor.to_string()));
    }

    select(&mut app, &snap, SHELL);
    update(&mut app, Key::Char('x'), &snap);
    assert!(matches!(
        app.mode,
        Mode::Confirm(Request {
            action: Action::Terminate,
            ..
        })
    ));
}

#[test]
fn selection_follows_pid_across_resort() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 77);
    update(&mut app, Key::Char('s'), &snap);
    update(&mut app, Key::Char('r'), &snap);
    assert_eq!(app.selection, Selection::Pid(77));
}

#[test]
fn selection_follows_pid_across_refresh() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, 77);
    assert_eq!(pids(&app, &snap)[1], 77);

    let mut next = snapshot();
    for p in &mut next.procs {
        if p.pid == 77 {
            p.readable.as_mut().unwrap().cpu = 0.1;
        }
    }
    app.sync(&next);
    assert_eq!(app.selection, Selection::Pid(77));
    assert_ne!(pids(&app, &next)[1], 77);
    assert_eq!(update(&mut app, Key::Down, &next), None);
    let order = pids(&app, &next);
    let at = order.iter().position(|&p| p == 77).unwrap();
    assert_eq!(app.selection, Selection::Pid(order[at + 1]));
}

#[test]
fn vanished_selection_moves_to_same_row() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    select(&mut app, &snap, TERMINAL);
    assert_eq!(pids(&app, &snap)[2], TERMINAL);

    let mut next = snapshot();
    next.procs.retain(|p| p.pid != TERMINAL);
    app.sync(&next);
    assert_eq!(app.selection, Selection::Pid(pids(&app, &next)[2]));

    let mut tail = snapshot();
    tail.procs.retain(|p| p.pid == 42 || p.pid == 77);
    app.sync(&tail);
    assert_eq!(app.selection, Selection::Pid(77));
}

#[test]
fn empty_rows_clear_selection() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('/'), &snap);
    type_text(&mut app, &snap, "nothing-matches");
    update(&mut app, Key::Enter, &snap);
    assert_eq!(app.selection, Selection::Top);
    assert_eq!(update(&mut app, Key::Char('x'), &snap), None);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.status, None);
}

#[test]
fn movement_keys() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    let order = pids(&app, &snap);
    press(&mut app, &snap, &[Key::Char('j'), Key::Down]);
    assert_eq!(app.selection, Selection::Pid(order[2]));
    update(&mut app, Key::Char('k'), &snap);
    assert_eq!(app.selection, Selection::Pid(order[1]));
    update(&mut app, Key::Up, &snap);
    update(&mut app, Key::Up, &snap);
    assert_eq!(app.selection, Selection::Pid(order[0]));
    update(&mut app, Key::Char('G'), &snap);
    assert_eq!(app.selection, Selection::Pid(order[6]));
    update(&mut app, Key::Char('g'), &snap);
    assert_eq!(app.selection, Selection::Pid(order[0]));
    update(&mut app, Key::PageDown, &snap);
    assert_eq!(app.selection, Selection::Pid(order[3]));
    update(&mut app, Key::PageDown, &snap);
    update(&mut app, Key::PageDown, &snap);
    assert_eq!(app.selection, Selection::Pid(order[6]));
    update(&mut app, Key::PageUp, &snap);
    assert_eq!(app.selection, Selection::Pid(order[3]));
}

#[test]
fn scroll_keeps_selection_visible() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('G'), &snap);
    assert_eq!(app.scroll, 4);
    update(&mut app, Key::Char('k'), &snap);
    assert_eq!(app.scroll, 4);
    press(&mut app, &snap, &[Key::Char('k'), Key::Char('k')]);
    assert_eq!(app.scroll, 3);
    update(&mut app, Key::Char('g'), &snap);
    assert_eq!(app.scroll, 0);
}

#[test]
fn control_results_become_status_line() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    let req = Request {
        target: target(420, "sleep"),
        action: Action::Suspend,
    };
    app.on_applied(&req, Ok(()));
    assert_eq!(app.status.as_deref(), Some("sleep(420) 일시 정지 완료"));
    app.on_applied(&req, Err(ControlError::Gone));
    assert_eq!(app.status.as_deref(), Some("이미 종료된 프로세스입니다"));
    update(&mut app, Key::Char('j'), &snap);
    assert_eq!(app.status, None);
}
