use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;
use ratatui::text::Span;
use salpi::app::{Action, App, Key, Request, Selection, Target, update};
use salpi::collect::{
    Cpu, Disk, IoRate, Mem, NetRate, Pressure, Proc, ProcDetail, RunState, Snapshot,
};
use salpi::history::History;
use salpi::ui::{draw, table_rows};

const GB: u64 = 1024 * 1024 * 1024;

fn readable(pid: u32, name: &str, cpu: f32, mem: u64, state: RunState) -> Proc {
    Proc {
        pid,
        name: name.to_string(),
        readable: Some(ProcDetail {
            parent: Some(1),
            user: "ygcho".to_string(),
            cpu,
            mem,
            state,
            start_time: 1_000 + pid as u64,
        }),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        cpu: Cpu {
            total: 23.5,
            cores: vec![10.0, 90.0, 0.0, 100.0],
            load: [1.25, 1.5, 2.0],
        },
        mem: Mem {
            total: 16 * GB,
            used: 8 * GB,
            swap_used: GB,
            swap_total: 2 * GB,
            pressure: Pressure::Warn,
        },
        disks: vec![
            Disk {
                mount: "/".to_string(),
                total: 500 * GB,
                available: 250 * GB,
            },
            Disk {
                mount: "/Volumes/USB".to_string(),
                total: 4 * GB,
                available: 3 * GB,
            },
        ],
        disk_io: IoRate {
            read: 2048,
            write: 0,
        },
        net: NetRate {
            rx: 1536 * 1024,
            tx: 512,
        },
        procs: vec![
            readable(42, "Safari", 50.0, 2 * GB, RunState::Run),
            readable(77, "mds", 20.0, 100 * 1024 * 1024, RunState::Run),
            readable(420, "sleep", 0.0, 1024 * 1024, RunState::Stop),
            Proc {
                pid: 88,
                name: "WindowServer".to_string(),
                readable: None,
            },
            Proc {
                pid: 9,
                name: "kernel_task".to_string(),
                readable: None,
            },
        ],
        ..Snapshot::default()
    }
}

fn history(snap: &Snapshot) -> History {
    let mut hist = History::default();
    for _ in 0..10 {
        hist.record(snap);
    }
    hist
}

fn render(width: u16, height: u16, app: &mut App, snap: &Snapshot) -> Buffer {
    let hist = history(snap);
    app.page = table_rows(width, height);
    app.sync(snap);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal.draw(|f| draw(f, app, snap, &hist)).expect("draw");
    terminal.backend().buffer().clone()
}

/// Screen rows as text. A double-width character occupies two cells; the second is skipped.
fn lines(buf: &Buffer) -> Vec<String> {
    let width = buf.area.width as usize;
    buf.content
        .chunks(width)
        .map(|row| {
            let mut text = String::new();
            let mut skip = 0;
            for cell in row {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                text.push_str(cell.symbol());
                skip = Span::raw(cell.symbol()).width().saturating_sub(1);
            }
            text
        })
        .collect()
}

fn screen(buf: &Buffer) -> String {
    lines(buf).join("\n")
}

fn row_of(buf: &Buffer, needle: &str) -> usize {
    lines(buf)
        .iter()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| {
            panic!("{needle:?} not on screen:\n{}", screen(buf));
        })
}

fn app_on(snap: &Snapshot) -> App {
    let mut app = App::new(4242);
    app.sync(snap);
    app
}

#[test]
fn table_capacity_per_screen_size() {
    assert_eq!(table_rows(100, 30), 19);
    assert_eq!(table_rows(80, 24), 6);
    assert_eq!(table_rows(60, 10), 0);
    assert_eq!(table_rows(39, 30), 0);
}

#[test]
fn wide_screen_puts_four_panels_in_one_row() {
    let snap = snapshot();
    let buf = render(100, 30, &mut app_on(&snap), &snap);
    let top = row_of(&buf, "CPU");
    for title in ["MEM", "DISK", "NET"] {
        assert_eq!(row_of(&buf, title), top, "{title} beside CPU");
    }
    let text = screen(&buf);
    for value in [
        "전체 23.5%",
        "부하 1.25 1.50 2.00",
        "사용 8.0 / 16.0 GB",
        "압력 주의",
        "스왑 1.0 / 2.0 GB",
        "/ 50% 250.0 / 500.0 GB",
        "읽기 2.0 KB/s",
        "쓰기 0 B/s",
        "USB 25% 1.0 / 4.0 GB",
        "받기 1.5 MB/s",
        "보내기 512 B/s",
    ] {
        assert!(text.contains(value), "{value:?} missing:\n{text}");
    }
}

#[test]
fn wide_screen_lists_processes_and_hides_unreadable() {
    let snap = snapshot();
    let buf = render(100, 30, &mut app_on(&snap), &snap);
    let header = &lines(&buf)[row_of(&buf, "PID")];
    for column in ["이름", "사용자", "CPU%", "메모리", "상태"] {
        assert!(
            header.contains(column),
            "{column:?} not in header {header:?}"
        );
    }
    let safari = &lines(&buf)[row_of(&buf, "Safari")];
    for cell in ["42", "ygcho", "50.0", "2.0 GB", "실행"] {
        assert!(safari.contains(cell), "{cell:?} not in {safari:?}");
    }
    assert!(lines(&buf)[row_of(&buf, "sleep")].contains("정지"));
    assert!(row_of(&buf, "Safari") < row_of(&buf, "mds"));
    let text = screen(&buf);
    assert!(!text.contains("WindowServer"));
    assert!(text.contains("조회 불가 2개 숨김"));
    assert!(lines(&buf).last().unwrap().contains("q 끝내기"));
}

#[test]
fn selected_row_is_highlighted() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    app.selection = Selection::Pid(77);
    let buf = render(100, 30, &mut app, &snap);
    let highlighted = |row: usize| {
        let y = row as u16;
        buf[(5, y)].modifier.contains(Modifier::REVERSED)
    };
    assert!(highlighted(row_of(&buf, "mds")));
    assert!(!highlighted(row_of(&buf, "Safari")));
}

#[test]
fn top_row_is_highlighted_before_any_move() {
    let snap = snapshot();
    let buf = render(100, 30, &mut app_on(&snap), &snap);
    let y = row_of(&buf, "Safari") as u16;
    assert!(buf[(5, y)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn unreadable_rows_show_dashes_when_toggled() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('a'), &snap);
    let buf = render(100, 30, &mut app, &snap);
    let row = &lines(&buf)[row_of(&buf, "WindowServer")];
    assert_eq!(
        row.split_whitespace().filter(|t| *t == "-").count(),
        4,
        "{row:?}"
    );
    assert!(row_of(&buf, "WindowServer") > row_of(&buf, "sleep"));
    assert!(row_of(&buf, "kernel_task") > row_of(&buf, "sleep"));
}

#[test]
fn medium_screen_uses_two_by_two_grid_with_table() {
    let snap = snapshot();
    let buf = render(80, 24, &mut app_on(&snap), &snap);
    let top = row_of(&buf, "CPU");
    assert_eq!(row_of(&buf, "MEM"), top);
    let second = row_of(&buf, "DISK");
    assert!(second > top);
    assert_eq!(row_of(&buf, "NET"), second);
    assert!(row_of(&buf, "PID") > second);
    assert!(screen(&buf).contains("Safari"));
}

#[test]
fn small_screen_hides_table_and_keeps_summary() {
    let snap = snapshot();
    let buf = render(60, 10, &mut app_on(&snap), &snap);
    let text = screen(&buf);
    for title in ["CPU", "MEM", "DISK", "NET"] {
        assert!(text.contains(title), "{title} missing:\n{text}");
    }
    assert_eq!(row_of(&buf, "MEM"), row_of(&buf, "CPU"));
    assert!(row_of(&buf, "DISK") > row_of(&buf, "CPU"));
    assert!(!text.contains("PID"));
    assert!(!text.contains("Safari"));
    assert!(text.contains("전체 23.5%"));
}

#[test]
fn tiny_screen_asks_for_a_bigger_window() {
    let snap = snapshot();
    for (w, h) in [(39, 20), (80, 7)] {
        let buf = render(w, h, &mut app_on(&snap), &snap);
        let text = screen(&buf);
        assert!(text.contains("창을 키워 주세요"), "{w}x{h}:\n{text}");
        assert!(!text.contains("CPU"));
    }
}

#[test]
fn confirm_window_names_process_and_signal() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    app.selection = Selection::Pid(420);
    update(&mut app, Key::Char('x'), &snap);
    let text = screen(&render(100, 30, &mut app, &snap));
    assert!(text.contains("sleep(420)"), "{text}");
    assert!(
        text.contains("종료 요청(SIGTERM) 신호를 보낼까요?"),
        "{text}"
    );
    assert!(text.contains("y 승인 · 그 밖의 키 취소"));
}

#[test]
fn confirm_window_fits_small_screen() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    app.mode = salpi::app::Mode::Confirm(Request {
        target: Target {
            pid: 420,
            start_time: 1420,
            name: "sleep".to_string(),
        },
        action: Action::Kill,
    });
    let text = screen(&render(60, 10, &mut app, &snap));
    assert!(
        text.contains("강제 종료(SIGKILL) 신호를 보낼까요?"),
        "{text}"
    );
}

#[test]
fn help_lists_every_action_from_the_table() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    update(&mut app, Key::Char('?'), &snap);
    let text = screen(&render(100, 30, &mut app, &snap));
    for entry in [
        "종료 요청(SIGTERM), 확인 필요",
        "강제 종료(SIGKILL), 확인 필요",
        "일시 정지(SIGSTOP)",
        "재개(SIGCONT)",
        "정렬 기준 순환",
        "끝내기",
    ] {
        assert!(text.contains(entry), "{entry:?} missing:\n{text}");
    }
}

#[test]
fn bottom_line_shows_filter_input_then_control_result() {
    let snap = snapshot();
    let mut app = app_on(&snap);
    for key in [Key::Char('/'), Key::Char('s'), Key::Char('a')] {
        update(&mut app, key, &snap);
    }
    let buf = render(100, 30, &mut app, &snap);
    assert!(lines(&buf).last().unwrap().contains("필터: sa"));
    assert!(screen(&buf).contains("필터 \"sa\""));
    assert!(screen(&buf).contains("Safari"));
    assert!(!screen(&buf).contains("mds"));

    update(&mut app, Key::Enter, &snap);
    let req = Request {
        target: Target {
            pid: 42,
            start_time: 1042,
            name: "Safari".to_string(),
        },
        action: Action::Suspend,
    };
    app.on_applied(&req, Ok(()));
    let buf = render(100, 30, &mut app, &snap);
    assert!(
        lines(&buf)
            .last()
            .unwrap()
            .contains("Safari(42) 일시 정지 완료")
    );
}
