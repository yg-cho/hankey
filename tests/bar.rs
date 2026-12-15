use salpi::app::{Action, Request, Target};
use salpi::bar::{
    CPU_TOP, Frozen, GONE, Level, MEM_TOP, Row, STOPPED, Segment, TitleStyle, gauge, rows, title,
};
use salpi::collect::{Cpu, Disk, Mem, NetRate, Pressure, Proc, ProcDetail, RunState, Snapshot};

const GB: u64 = 1 << 30;
const MB: u64 = 1 << 20;

fn proc(pid: u32, name: &str, cpu: f32, mem: u64, state: RunState) -> Proc {
    Proc {
        pid,
        name: name.to_string(),
        readable: Some(ProcDetail {
            parent: Some(1),
            user: "me".to_string(),
            cpu,
            mem,
            state,
            start_time: 1_000 + u64::from(pid),
        }),
    }
}

fn target(pid: u32, name: &str) -> Target {
    Target {
        pid,
        start_time: 1_000 + u64::from(pid),
        name: name.to_string(),
    }
}

fn snapshot(cpu: f32, mem_used: u64, pressure: Pressure, procs: Vec<Proc>) -> Snapshot {
    Snapshot {
        cpu: Cpu {
            total: cpu,
            cores: vec![cpu; 4],
            load: [2.5, 3.0, 2.75],
        },
        mem: Mem {
            total: 16 * GB,
            used: mem_used,
            swap_used: 0,
            swap_total: 0,
            pressure,
        },
        disks: vec![
            Disk {
                mount: "/".to_string(),
                total: 100 * GB,
                available: 55 * GB,
            },
            Disk {
                mount: "/Volumes/USB".to_string(),
                total: 10 * GB,
                available: 9 * GB,
            },
        ],
        net: NetRate {
            rx: 2 * MB,
            tx: 512,
        },
        procs,
        ..Snapshot::default()
    }
}

fn busy() -> Snapshot {
    let unreadable = Proc {
        pid: 90,
        name: "root-daemon".to_string(),
        readable: None,
    };
    snapshot(
        23.4,
        13 * GB,
        Pressure::Normal,
        vec![
            unreadable,
            proc(10, "a", 1.0, 800 * MB, RunState::Run),
            proc(11, "b", 2.0, 700 * MB, RunState::Run),
            proc(12, "c", 3.0, 600 * MB, RunState::Run),
            proc(13, "d", 4.0, 500 * MB, RunState::Run),
            proc(14, "e", 5.0, 400 * MB, RunState::Run),
            proc(15, "f", 6.0, 300 * MB, RunState::Run),
            proc(16, "yes", 99.5, MB, RunState::Run),
            proc(17, "paused", 0.0, 50 * MB, RunState::Stop),
        ],
    )
}

fn processes_in(rows: &[Row], section: &'static str) -> Vec<(Target, String)> {
    let start = rows
        .iter()
        .position(|r| *r == Row::Section(section))
        .unwrap_or_else(|| panic!("section {section} missing"));
    rows[start + 1..]
        .iter()
        .map_while(|r| match r {
            Row::Process { target, title, .. } => Some((target.clone(), title.clone())),
            _ => None,
        })
        .collect()
}

fn pids(list: &[(Target, String)]) -> Vec<u32> {
    list.iter().map(|(t, _)| t.pid).collect()
}

fn text(segments: &[Segment]) -> String {
    segments.iter().map(|s| s.text.as_str()).collect()
}

fn levels(segments: &[Segment]) -> Vec<Option<Level>> {
    segments.iter().map(|s| s.level).collect()
}

#[test]
fn text_title_shows_rounded_cpu_and_memory_percent_in_menu_bar_color() {
    let t = title(
        &snapshot(23.4, 13 * GB, Pressure::Normal, vec![]),
        TitleStyle::Text,
    );
    assert_eq!(text(&t), "CPU 23%  MEM 81%");
    assert!(levels(&t).iter().all(Option::is_none), "{t:?}");
}

#[test]
fn text_title_keeps_two_digit_width_for_one_digit_values() {
    let snap = snapshot(4.6, 16 * GB, Pressure::Normal, vec![]);
    assert_eq!(
        text(&title(&snap, TitleStyle::Text)),
        "CPU \u{2007}5%  MEM 100%"
    );
}

#[test]
fn text_title_warns_under_memory_pressure() {
    for (pressure, warned) in [
        (Pressure::Normal, false),
        (Pressure::Warn, true),
        (Pressure::Critical, true),
        (Pressure::Unknown, false),
    ] {
        let t = text(&title(
            &snapshot(23.4, 13 * GB, pressure, vec![]),
            TitleStyle::Text,
        ));
        assert_eq!(t.starts_with('!'), warned, "{pressure:?}: {t}");
        assert!(t.ends_with("CPU 23%  MEM 81%"), "{t}");
    }
}

#[test]
fn numbers_title_shows_cpu_then_memory_each_in_its_level() {
    let t = title(
        &snapshot(23.4, 13 * GB, Pressure::Warn, vec![]),
        TitleStyle::Numbers,
    );
    assert_eq!(text(&t), "23 81");
    assert_eq!(
        levels(&t),
        [Some(Level::Normal), None, Some(Level::Elevated)]
    );

    let t = title(
        &snapshot(4.6, 16 * GB, Pressure::Normal, vec![]),
        TitleStyle::Numbers,
    );
    assert_eq!(text(&t), "\u{2007}5 100");
}

#[test]
fn bars_title_shows_cpu_then_memory_blocks_each_in_its_level() {
    let t = title(
        &snapshot(23.4, 13 * GB, Pressure::Normal, vec![]),
        TitleStyle::Bars,
    );
    assert_eq!(text(&t), "▂\u{2009}▇");
    assert_eq!(levels(&t), [Some(Level::Normal), None, Some(Level::Normal)]);

    let t = title(
        &snapshot(0.0, 0, Pressure::Normal, vec![]),
        TitleStyle::Bars,
    );
    assert_eq!(text(&t), "▁\u{2009}▁");
    let t = title(
        &snapshot(100.0, 16 * GB, Pressure::Normal, vec![]),
        TitleStyle::Bars,
    );
    assert_eq!(text(&t), "█\u{2009}█");
}

#[test]
fn bar_block_steps_up_every_eighth_of_usage() {
    for (cpu, block) in [
        (0.0, '▁'),
        (12.0, '▁'),
        (13.0, '▂'),
        (24.0, '▂'),
        (25.0, '▃'),
        (37.0, '▃'),
        (38.0, '▄'),
        (50.0, '▅'),
        (63.0, '▆'),
        (75.0, '▇'),
        (87.0, '▇'),
        (88.0, '█'),
        (100.0, '█'),
        (130.0, '█'),
    ] {
        let t = title(
            &snapshot(cpu, 0, Pressure::Normal, vec![]),
            TitleStyle::Bars,
        );
        assert_eq!(t[0].text, block.to_string(), "cpu {cpu}");
    }
}

#[test]
fn cpu_level_is_normal_below_50_elevated_below_80_high_from_80() {
    for (cpu, level) in [
        (0.0, Level::Normal),
        (49.0, Level::Normal),
        (49.6, Level::Elevated),
        (50.0, Level::Elevated),
        (79.0, Level::Elevated),
        (80.0, Level::High),
        (100.0, Level::High),
    ] {
        for style in [TitleStyle::Bars, TitleStyle::Numbers] {
            let t = title(&snapshot(cpu, 0, Pressure::Normal, vec![]), style);
            assert_eq!(t[0].level, Some(level), "cpu {cpu} {style:?}");
        }
    }
}

#[test]
fn memory_level_follows_pressure_not_usage() {
    for (used, pressure, level) in [
        (15 * GB, Pressure::Normal, Some(Level::Normal)),
        (2 * GB, Pressure::Warn, Some(Level::Elevated)),
        (2 * GB, Pressure::Critical, Some(Level::High)),
        (15 * GB, Pressure::Unknown, None),
    ] {
        for style in [TitleStyle::Bars, TitleStyle::Numbers] {
            let t = title(&snapshot(10.0, used, pressure, vec![]), style);
            assert_eq!(t[2].level, level, "{pressure:?} {style:?}");
        }
    }
}

#[test]
fn style_keys_round_trip_and_reject_unknown_names() {
    for style in TitleStyle::ALL {
        assert_eq!(TitleStyle::from_key(style.key()), Some(style));
    }
    assert_eq!(TitleStyle::from_key("bars"), Some(TitleStyle::Bars));
    assert_eq!(TitleStyle::from_key("Bars"), None);
    assert_eq!(TitleStyle::from_key(""), None);
}

#[test]
fn gauge_fills_cells_by_rounded_fraction() {
    assert_eq!(gauge(0.0, 10), "▁▁▁▁▁▁▁▁▁▁");
    assert_eq!(gauge(1.0, 10), "▇▇▇▇▇▇▇▇▇▇");
    assert_eq!(gauge(0.25, 10), "▇▇▇▁▁▁▁▁▁▁");
    assert_eq!(gauge(0.24, 10), "▇▇▁▁▁▁▁▁▁▁");
    assert_eq!(gauge(0.04, 10), "▁▁▁▁▁▁▁▁▁▁");
    assert_eq!(gauge(0.05, 10), "▇▁▁▁▁▁▁▁▁▁");
}

#[test]
fn gauge_clamps_out_of_range_fractions() {
    assert_eq!(gauge(-0.5, 5), "▁▁▁▁▁");
    assert_eq!(gauge(1.7, 5), "▇▇▇▇▇");
    assert_eq!(gauge(f64::NAN, 5), "▁▁▁▁▁");
}

#[test]
fn top_lists_take_five_readable_processes_by_value() {
    let frozen = Frozen::pick(&busy());
    let pids = |list: &[Target]| list.iter().map(|t| t.pid).collect::<Vec<_>>();
    assert_eq!(pids(&frozen.cpu_top), [16, 15, 14, 13, 12]);
    assert_eq!(pids(&frozen.mem_top), [10, 11, 12, 13, 14]);
    assert_eq!(frozen.stopped, [target(17, "paused")]);
    assert_eq!(frozen.cpu_top[0], target(16, "yes"));
}

#[test]
fn rows_lay_out_summary_sections_and_tail_in_order() {
    let snap = busy();
    let frozen = Frozen::pick(&snap);
    let rows = rows(&snap, &frozen, Some("yes(16) 일시 정지 완료"), true);

    let Row::Summary(cpu) = &rows[0] else {
        panic!("first row {:?}", rows[0])
    };
    assert_eq!(cpu, "CPU  23%  ▇▇▁▁▁▁▁▁▁▁  부하 2.50 3.00 2.75");
    assert_eq!(
        rows[1],
        Row::Summary("메모리  81%  ▇▇▇▇▇▇▇▇▁▁  13.0 / 16.0 GB  압력 정상".to_string())
    );
    assert_eq!(
        rows[2],
        Row::Summary("디스크 / 45% 남음 55.0 GB, USB 10% 남음 9.0 GB".to_string())
    );
    assert_eq!(
        rows[3],
        Row::Summary("네트워크 받기 2.0 MB/s  보내기 512 B/s".to_string())
    );
    assert_eq!(rows[4], Row::Separator);
    assert_eq!(rows[5], Row::Section(CPU_TOP));
    assert_eq!(rows[11], Row::Section(MEM_TOP));
    assert_eq!(rows[17], Row::Section(STOPPED));
    assert_eq!(
        rows[19..],
        [
            Row::LastResult("최근 동작: yes(16) 일시 정지 완료".to_string()),
            Row::Separator,
            Row::StyleMenu,
            Row::OpenDetail,
            Row::Quit,
        ]
    );
    assert_eq!(
        processes_in(&rows, CPU_TOP)[0].1,
        format!("{:<18} {:>9}", "yes", "99.5%")
    );
    assert_eq!(
        processes_in(&rows, MEM_TOP)[0].1,
        format!("{:<18} {:>9}", "a", "800.0 MB")
    );
}

#[test]
fn optional_rows_are_hidden_when_empty() {
    let mut snap = busy();
    snap.procs.retain(|p| p.pid != 17);
    let frozen = Frozen::pick(&snap);
    let rows = rows(&snap, &frozen, None, false);

    assert!(!rows.contains(&Row::Section(STOPPED)));
    assert!(!rows.iter().any(|r| matches!(r, Row::LastResult(_))));
    assert!(!rows.contains(&Row::OpenDetail));
    assert_eq!(rows[rows.len() - 2..], [Row::StyleMenu, Row::Quit]);
}

#[test]
fn frozen_rows_keep_order_and_members_when_ranks_change() {
    let before = busy();
    let frozen = Frozen::pick(&before);
    let order_before = pids(&processes_in(&rows(&before, &frozen, None, true), CPU_TOP));

    let mut after = busy();
    for p in &mut after.procs {
        if let Some(d) = p.readable.as_mut() {
            d.cpu = if p.pid == 16 {
                0.5
            } else {
                50.0 + p.pid as f32
            };
        }
    }
    after
        .procs
        .push(proc(20, "newcomer", 400.0, 4 * GB, RunState::Run));
    let cpu_rows = processes_in(&rows(&after, &frozen, None, true), CPU_TOP);

    assert_eq!(pids(&cpu_rows), order_before);
    assert_eq!(cpu_rows[0].1, format!("{:<18} {:>9}", "yes", "0.5%"));
    assert_eq!(cpu_rows[1].1, format!("{:<18} {:>9}", "f", "65.0%"));
}

#[test]
fn vanished_or_reused_pid_rows_stay_and_read_gone() {
    let before = busy();
    let frozen = Frozen::pick(&before);

    let mut after = busy();
    after.procs.retain(|p| p.pid != 16);
    let mut reused = proc(15, "other", 80.0, MB, RunState::Run);
    reused.readable.as_mut().unwrap().start_time = 9_999;
    after.procs.retain(|p| p.pid != 15);
    after.procs.push(reused);
    let cpu_rows = processes_in(&rows(&after, &frozen, None, true), CPU_TOP);

    assert_eq!(pids(&cpu_rows), [16, 15, 14, 13, 12]);
    assert_eq!(cpu_rows[0].1, format!("{:<18} {:>9}", "yes", GONE));
    assert_eq!(cpu_rows[1].1, format!("{:<18} {:>9}", "f", GONE));
}

#[test]
fn process_menu_items_carry_pid_start_time_and_action() {
    let snap = busy();
    let frozen = Frozen::pick(&snap);
    let rows = rows(&snap, &frozen, None, true);
    let actions_of = |section: &'static str, pid: u32| {
        let start = rows
            .iter()
            .position(|r| *r == Row::Section(section))
            .unwrap();
        rows[start + 1..]
            .iter()
            .find_map(|r| match r {
                Row::Process {
                    target, actions, ..
                } if target.pid == pid => Some(actions.clone()),
                _ => None,
            })
            .unwrap()
    };

    let top = actions_of(CPU_TOP, 16);
    let yes = target(16, "yes");
    let requests: Vec<Request> = top.iter().map(|a| a.request.clone()).collect();
    assert_eq!(
        requests,
        [
            Action::Terminate,
            Action::Kill,
            Action::Suspend,
            Action::Resume
        ]
        .map(|action| {
            Request {
                target: yes.clone(),
                action,
            }
        })
    );
    let titles: Vec<(&str, Option<&str>)> = top
        .iter()
        .map(|a| (a.title.as_str(), a.confirm.as_deref()))
        .collect();
    assert_eq!(
        titles,
        [
            ("종료 요청 · yes (16)", Some("yes (16) 종료 요청 확인")),
            ("강제 종료 · yes (16)", Some("yes (16) 강제 종료 확인")),
            ("일시 정지 · yes (16)", None),
            ("재개 · yes (16)", None),
        ]
    );

    let stopped = actions_of(STOPPED, 17);
    let kinds: Vec<Action> = stopped.iter().map(|a| a.request.action).collect();
    assert_eq!(kinds, [Action::Resume, Action::Terminate, Action::Kill]);
    assert!(
        stopped
            .iter()
            .all(|a| a.request.target == target(17, "paused"))
    );
}

#[test]
fn long_names_are_clipped_to_the_name_column() {
    let snap = snapshot(
        1.0,
        GB,
        Pressure::Normal,
        vec![proc(
            30,
            "com.apple.WebKit.WebContent",
            9.0,
            MB,
            RunState::Run,
        )],
    );
    let frozen = Frozen::pick(&snap);
    let cpu_rows = processes_in(&rows(&snap, &frozen, None, true), CPU_TOP);
    assert_eq!(
        cpu_rows[0].1,
        format!("{:<18} {:>9}", "com.apple.WebKit.…", "9.0%")
    );
}
