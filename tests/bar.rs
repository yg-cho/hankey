use salpi::app::{Action, Request, Target};
use std::net::Ipv4Addr;

use salpi::bar::{
    Bar, CPU_TOP, Fact, Frozen, GONE, Level, MEM_TOP, Panel, Row, STOPPED, Section, Segment,
    TitleStyle, battery_level, panel, rows, same_shape, storage_level, title,
};
use salpi::collect::{Cpu, Disk, Mem, NetRate, Pressure, Proc, ProcDetail, RunState, Snapshot};
use salpi::history::Ring;
use salpi::readings::{Battery, CpuSplit, Link, LinkKind, MemSplit, PowerSource};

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

/// Each process row as its target and `name|value`.
fn processes_in(rows: &[Row], section: &'static str) -> Vec<(Target, String)> {
    let start = rows
        .iter()
        .position(|r| *r == Row::Section(section))
        .unwrap_or_else(|| panic!("section {section} missing"));
    rows[start + 1..]
        .iter()
        .map_while(|r| match r {
            Row::Process {
                target,
                name,
                value,
                ..
            } => Some((target.clone(), format!("{name}|{value}"))),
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
fn top_lists_take_five_readable_processes_by_value() {
    let frozen = Frozen::pick(&busy());
    let pids = |list: &[Target]| list.iter().map(|t| t.pid).collect::<Vec<_>>();
    assert_eq!(pids(&frozen.cpu_top), [16, 15, 14, 13, 12]);
    assert_eq!(pids(&frozen.mem_top), [10, 11, 12, 13, 14]);
    assert_eq!(frozen.stopped, [target(17, "paused")]);
    assert_eq!(frozen.cpu_top[0], target(16, "yes"));
}

#[test]
fn rows_put_the_panel_first_then_process_sections_and_tail() {
    let snap = busy();
    let frozen = Frozen::pick(&snap);
    let rows = rows(&snap, &frozen, Some("yes(16) 일시 정지 완료"), true);

    assert_eq!(
        rows[..3],
        [Row::Panel, Row::Separator, Row::Section(CPU_TOP)]
    );
    assert_eq!(rows[8], Row::Section(MEM_TOP));
    assert_eq!(rows[14], Row::Section(STOPPED));
    assert_eq!(
        rows[16..],
        [
            Row::LastResult("최근 동작: yes(16) 일시 정지 완료".to_string()),
            Row::Separator,
            Row::StyleMenu,
            Row::OpenDetail,
            Row::Quit,
        ]
    );
    assert_eq!(processes_in(&rows, CPU_TOP)[0].1, "yes|99.5%");
    assert_eq!(processes_in(&rows, MEM_TOP)[0].1, "a|800.0 MB");
}

fn texts(panel: &Panel) -> Vec<String> {
    panel.sections.iter().map(Section::text).collect()
}

fn line_widths(section: &Section) -> Vec<usize> {
    section.lines.iter().map(Vec::len).collect()
}

fn no_history() -> Ring {
    Ring::default()
}

fn full() -> Snapshot {
    let mut snap = snapshot(25.0, 13 * GB, Pressure::Warn, Vec::new());
    snap.disks.truncate(1);
    snap.cpu_split = Some(CpuSplit {
        system: 8.0,
        user: 17.125,
        idle: 74.875,
    });
    snap.mem_split = Some(MemSplit {
        app: 3 * GB + GB / 5,
        wired: 6 * GB,
        compressed: 5 * GB,
    });
    snap.battery = Some(Battery {
        charge: Some(62.0),
        source: Some(PowerSource::Adapter { charging: true }),
        health: Some(100.0),
        cycles: Some(57),
        celsius: Some(30.12),
    });
    snap.link = Some(Link {
        interface: "en0".to_string(),
        kind: LinkKind::WiFi,
        ipv4: Some(Ipv4Addr::new(10, 1, 2, 3)),
    });
    snap.net = NetRate {
        rx: 8_400,
        tx: 4_300,
    };
    snap
}

#[test]
fn panel_shows_five_sections_in_runcat_order_from_a_fixed_snapshot() {
    let panel = panel(&full(), &no_history());
    assert_eq!(
        texts(&panel),
        [
            "CPU: 25.1%\n시스템: 8.0%\n사용자: 17.1%\n대기: 74.9%\n부하 1분: 2.50\n5분: 3.00\n15분: 2.75",
            "메모리: 81.2%\n압력: 68.8% 주의\n앱: 3.2 GB\n와이어드: 6.0 GB\n압축됨: 5.0 GB",
            "저장 용량: 45.0%\n남은 용량: 59.1 GB\n사용 / 전체: 48.3 GB / 107.4 GB",
            "배터리: 62%\n전원: 충전 중\n성능 최대치: 100.0%\n사이클: 57\n온도: 30.1°C",
            "네트워크: Wi-Fi\n↑ 업로드: 4.3 kB/s\n↓ 다운로드: 8.4 kB/s\n로컬 IP: 10.1.2.3",
        ]
    );
    let icons: Vec<&str> = panel.sections.iter().map(|s| s.icon).collect();
    assert_eq!(
        icons,
        [
            "cpu",
            "memorychip",
            "internaldrive",
            "battery.100percent.bolt",
            "network"
        ]
    );
    let bars: Vec<Option<Bar>> = panel.sections.iter().map(|s| s.bar).collect();
    let near = |bar: Option<Bar>, fraction: f64, level: Option<Level>| {
        let bar = bar.expect("bar");
        (bar.fraction - fraction).abs() < 1e-3 && bar.level == level
    };
    assert!(near(bars[0], 0.25125, Some(Level::Normal)));
    assert!(near(bars[1], 0.8125, Some(Level::Elevated)));
    assert!(near(bars[2], 0.45, Some(Level::Normal)));
    assert!(near(bars[3], 0.62, Some(Level::Normal)));
    assert_eq!(bars[4], None, "network has no bar");
}

#[test]
fn details_share_lines_in_even_columns() {
    let panel = panel(&full(), &no_history());
    let widths: Vec<Vec<usize>> = panel.sections.iter().map(line_widths).collect();
    assert_eq!(
        widths,
        [vec![3, 3], vec![2, 2], vec![2], vec![2, 2], vec![3]]
    );
}

#[test]
fn unreadable_facts_are_absent_instead_of_zero() {
    let mut snap = full();
    snap.cpu_split = None;
    snap.mem_split = None;
    snap.mem.pressure = Pressure::Unknown;
    snap.battery = Some(Battery {
        charge: None,
        source: None,
        health: None,
        cycles: None,
        celsius: None,
    });
    snap.link.as_mut().unwrap().ipv4 = None;
    let panel = panel(&snap, &no_history());
    assert_eq!(
        texts(&panel),
        [
            "CPU: 25.0%\n부하 1분: 2.50\n5분: 3.00\n15분: 2.75",
            "메모리: 81.2%",
            "저장 용량: 45.0%\n남은 용량: 59.1 GB\n사용 / 전체: 48.3 GB / 107.4 GB",
            "배터리: -",
            "네트워크: Wi-Fi\n↑ 업로드: 4.3 kB/s\n↓ 다운로드: 8.4 kB/s",
        ]
    );
    assert_eq!(
        panel.sections[1].bar.unwrap().level,
        None,
        "unknown pressure"
    );
    assert_eq!(panel.sections[3].bar, None, "no charge, no bar");
    assert!(panel.sections[3].lines.is_empty());
}

#[test]
fn pressure_fact_shows_whatever_part_is_known() {
    let pressure = |snap: &Snapshot| {
        panel(snap, &no_history()).sections[1]
            .lines
            .iter()
            .flatten()
            .find(|f| f.label == "압력")
            .map(|f| f.value.clone())
    };
    let mut snap = full();
    snap.mem.pressure = Pressure::Unknown;
    assert_eq!(pressure(&snap).as_deref(), Some("68.8%"));
    snap.mem_split = None;
    snap.mem.pressure = Pressure::Critical;
    assert_eq!(pressure(&snap).as_deref(), Some("위험"));
    assert_eq!(
        panel(&snap, &no_history()).sections[1].bar.unwrap().level,
        Some(Level::High)
    );
}

#[test]
fn no_battery_is_a_value_without_bar_or_details() {
    let mut snap = full();
    snap.battery = None;
    let battery = &panel(&snap, &no_history()).sections[3];
    assert_eq!(battery.text(), "배터리: 설치되지 않음");
    assert_eq!(battery.bar, None);
    assert!(battery.lines.is_empty());
}

#[test]
fn network_value_names_the_link_or_says_none() {
    let mut snap = full();
    let value = |snap: &Snapshot| panel(snap, &no_history()).sections[4].value.clone();
    snap.link.as_mut().unwrap().kind = LinkKind::Ethernet;
    assert_eq!(value(&snap), "이더넷");
    snap.link.as_mut().unwrap().kind = LinkKind::Other;
    assert_eq!(value(&snap), "en0");
    snap.link = None;
    let network = &panel(&snap, &no_history()).sections[4];
    assert_eq!(
        network.text(),
        "네트워크: 연결 없음\n↑ 업로드: 4.3 kB/s\n↓ 다운로드: 8.4 kB/s"
    );
    assert_eq!(network.bar, None);
}

#[test]
fn power_source_says_battery_adapter_or_charging() {
    let source = |source| {
        let mut snap = full();
        snap.battery.as_mut().unwrap().source = Some(source);
        panel(&snap, &no_history()).sections[3].lines[0][0].clone()
    };
    let fact = |value: &str| Fact {
        label: "전원".to_string(),
        value: value.to_string(),
    };
    assert_eq!(source(PowerSource::Battery), fact("배터리"));
    assert_eq!(
        source(PowerSource::Adapter { charging: false }),
        fact("어댑터")
    );
    assert_eq!(
        source(PowerSource::Adapter { charging: true }),
        fact("충전 중")
    );
}

#[test]
fn storage_level_is_elevated_from_75_and_high_from_90() {
    for (percent, level) in [
        (0.0, Level::Normal),
        (74.9, Level::Normal),
        (75.0, Level::Elevated),
        (89.9, Level::Elevated),
        (90.0, Level::High),
        (100.0, Level::High),
    ] {
        assert_eq!(storage_level(percent), level, "{percent}%");
    }
    let mut snap = full();
    snap.disks[0].available = 5 * GB;
    let bar = panel(&snap, &no_history()).sections[2].bar.unwrap();
    assert_eq!(bar.level, Some(Level::High));
}

#[test]
fn battery_level_is_normal_on_adapter_and_drops_at_40_and_20_on_battery() {
    let on_battery = Some(PowerSource::Battery);
    for (charge, level) in [
        (100.0, Level::Normal),
        (40.1, Level::Normal),
        (40.0, Level::Elevated),
        (20.1, Level::Elevated),
        (20.0, Level::High),
        (3.0, Level::High),
    ] {
        assert_eq!(
            battery_level(charge, on_battery),
            level,
            "{charge}% on battery"
        );
        assert_eq!(
            battery_level(charge, None),
            level,
            "{charge}% unknown source"
        );
    }
    for charging in [true, false] {
        let adapter = Some(PowerSource::Adapter { charging });
        assert_eq!(battery_level(5.0, adapter), Level::Normal);
    }
}

#[test]
fn cpu_history_passes_through_oldest_first() {
    let mut ring = Ring::default();
    for v in 0..70 {
        ring.push(v);
    }
    let panel = panel(&full(), &ring);
    assert_eq!(panel.sections[0].history, (10..70).collect::<Vec<u64>>());
    assert!(
        panel.sections[1..].iter().all(|s| s.history.is_empty()),
        "only CPU has a trend line"
    );
}

#[test]
fn several_volumes_get_one_named_line_each() {
    let storage = &panel(&busy(), &no_history()).sections[2];
    assert_eq!(storage.value, "45.0%");
    assert_eq!(
        storage.text(),
        "저장 용량: 45.0%\n/ 남은 용량: 59.1 GB\n/ 사용 / 전체: 48.3 GB / 107.4 GB\n\
         USB 남은 용량: 9.7 GB\nUSB 사용 / 전체: 1.1 GB / 10.7 GB"
    );
}

#[test]
fn same_shape_detects_a_row_appearing_while_the_menu_is_open() {
    let snap = full();
    let frozen = Frozen::pick(&busy());
    let before = rows(&snap, &frozen, None, true);

    let mut changed = snap.clone();
    changed.net.rx = 9_999_999;
    assert!(same_shape(&before, &rows(&changed, &frozen, None, true)));

    assert!(!same_shape(
        &before,
        &rows(&changed, &frozen, Some("yes(16) 재개 완료"), true)
    ));

    let mut other = frozen.clone();
    other.cpu_top[0] = target(99, "other");
    assert!(!same_shape(&before, &rows(&snap, &other, None, true)));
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
    assert_eq!(cpu_rows[0].1, "yes|0.5%");
    assert_eq!(cpu_rows[1].1, "f|65.0%");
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
    assert_eq!(cpu_rows[0].1, format!("yes|{GONE}"));
    assert_eq!(cpu_rows[1].1, format!("f|{GONE}"));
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
fn long_names_are_clipped_before_the_value_tab() {
    let snap = snapshot(
        1.0,
        GB,
        Pressure::Normal,
        vec![proc(
            30,
            "com.apple.WebKit.WebContent.Helper",
            9.0,
            MB,
            RunState::Run,
        )],
    );
    let frozen = Frozen::pick(&snap);
    let cpu_rows = processes_in(&rows(&snap, &frozen, None, true), CPU_TOP);
    assert_eq!(cpu_rows[0].1, "com.apple.WebKit.WebCon…|9.0%");
}
