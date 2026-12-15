use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, RenderDirection, Row, Sparkline, Table};

use crate::app::{self, ACTIONS, App, Mode, Request};
use crate::collect::{Disk, Pressure, Proc, RunState, Snapshot};
use crate::format::{bytes, percent, rate, used_of};
use crate::history::{History, Ring};

const MIN_WIDTH: u16 = 40;
const MIN_HEIGHT: u16 = 8;
const WIDE: u16 = 100;
const BORDER_ROWS: u16 = 2;
const PANEL_TEXT_ROWS: u16 = 3;
const PANEL_TREND_ROWS: u16 = 2;
const PANEL_HEIGHT: u16 = BORDER_ROWS + PANEL_TEXT_ROWS + PANEL_TREND_ROWS;
const TABLE_HEADER_ROWS: u16 = 1;
const TABLE_CHROME: u16 = BORDER_ROWS + TABLE_HEADER_ROWS;
const MIN_TABLE_ROWS: u16 = 5;

const DIM: Style = Style::new().fg(Color::DarkGray);
const NAV_HELP: [(&str, &str); 6] = [
    ("↑ ↓ j k", "선택 이동"),
    ("PgUp PgDn g G", "쪽 이동 · 처음 · 끝"),
    ("/", "필터 입력(이름 또는 PID), Enter 확정 · Esc 해제"),
    ("s", "정렬 기준 순환: CPU → 메모리 → PID → 이름"),
    ("r", "정렬 방향 뒤집기"),
    ("a", "조회 불가 프로세스 표시 전환"),
];

struct Areas {
    panels: [Rect; 4],
    table: Option<Rect>,
    status: Rect,
}

fn layout(area: Rect) -> Option<Areas> {
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return None;
    }
    let [body, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let wide = area.width >= WIDE;
    let summary_height = if wide { PANEL_HEIGHT } else { PANEL_HEIGHT * 2 };
    let (summary, table) = if body.height >= summary_height + TABLE_CHROME + MIN_TABLE_ROWS {
        let [s, t] =
            Layout::vertical([Constraint::Length(summary_height), Constraint::Fill(1)]).areas(body);
        (s, Some(t))
    } else {
        (body, None)
    };
    let panels = if wide {
        Layout::horizontal([Constraint::Ratio(1, 4); 4]).areas(summary)
    } else {
        let [top, bottom] = Layout::vertical([Constraint::Ratio(1, 2); 2]).areas(summary);
        let halves = Layout::horizontal([Constraint::Ratio(1, 2); 2]);
        let [a, b] = halves.areas(top);
        let [c, d] = halves.areas(bottom);
        [a, b, c, d]
    };
    Some(Areas {
        panels,
        table,
        status,
    })
}

pub fn table_rows(width: u16, height: u16) -> usize {
    layout(Rect::new(0, 0, width, height))
        .and_then(|a| a.table)
        .map_or(0, |t| t.height.saturating_sub(TABLE_CHROME) as usize)
}

pub fn draw(frame: &mut Frame, app: &App, snap: &Snapshot, hist: &History) {
    let area = frame.area();
    let Some(areas) = layout(area) else {
        let [middle] = Layout::vertical([Constraint::Length(1)])
            .flex(Flex::Center)
            .areas(area);
        frame.render_widget(Paragraph::new("창을 키워 주세요").centered(), middle);
        return;
    };
    let [cpu, mem, disk, net] = areas.panels;
    cpu_panel(frame, cpu, snap, hist);
    mem_panel(frame, mem, snap, hist);
    disk_panel(frame, disk, snap);
    net_panel(frame, net, snap, hist);
    if let Some(table) = areas.table {
        process_table(frame, table, app, snap);
    }
    frame.render_widget(Paragraph::new(status_line(app)), areas.status);
    match &app.mode {
        Mode::Confirm(req) => confirm_popup(frame, area, req),
        Mode::Help => help_popup(frame, area),
        Mode::Browse | Mode::Filter => {}
    }
}

fn panel(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line>, graph: Option<Sparkline>) {
    let block = Block::bordered().title(Span::styled(
        title,
        Style::new().add_modifier(Modifier::BOLD),
    ));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let text_height = (lines.len() as u16).min(inner.height);
    let [text, rest] =
        Layout::vertical([Constraint::Length(text_height), Constraint::Fill(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines), text);
    if let Some(graph) = graph {
        frame.render_widget(graph, rest);
    }
}

fn trend(ring: &Ring, max: Option<u64>, color: Color) -> Sparkline<'static> {
    let graph = Sparkline::default()
        .data(ring.iter().rev())
        .direction(RenderDirection::RightToLeft)
        .style(Style::new().fg(color));
    match max {
        Some(max) => graph.max(max),
        None => graph,
    }
}

fn cpu_panel(frame: &mut Frame, area: Rect, snap: &Snapshot, hist: &History) {
    const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let cores: String = snap
        .cpu
        .cores
        .iter()
        .map(|u| LEVELS[((u.clamp(0.0, 100.0) / 100.0) * 7.0).round() as usize])
        .collect();
    let [one, five, fifteen] = snap.cpu.load;
    let lines = vec![
        Line::from(format!("전체 {:.1}%", snap.cpu.total)),
        Line::from(format!("부하 {one:.2} {five:.2} {fifteen:.2}")),
        Line::from(vec![
            Span::raw("코어 "),
            Span::styled(cores, Style::new().fg(Color::Green)),
        ]),
    ];
    panel(
        frame,
        area,
        " CPU ",
        lines,
        Some(trend(&hist.cpu, Some(100), Color::Green)),
    );
}

fn mem_panel(frame: &mut Frame, area: Rect, snap: &Snapshot, hist: &History) {
    let m = &snap.mem;
    let (label, color) = match m.pressure {
        Pressure::Normal => ("정상", Color::Green),
        Pressure::Warn => ("주의", Color::Yellow),
        Pressure::Critical => ("위험", Color::Red),
        Pressure::Unknown => ("알 수 없음", Color::DarkGray),
    };
    let lines = vec![
        Line::from(format!("사용 {}", used_of(m.used, m.total))),
        Line::from(vec![
            Span::raw("압력 "),
            Span::styled(label, Style::new().fg(color)),
        ]),
        Line::from(format!("스왑 {}", used_of(m.swap_used, m.swap_total))),
    ];
    panel(
        frame,
        area,
        " MEM ",
        lines,
        Some(trend(&hist.mem, Some(m.total), Color::Magenta)),
    );
}

fn disk_line(d: &Disk) -> Line<'static> {
    let used = d.total.saturating_sub(d.available);
    let name = d.mount.strip_prefix("/Volumes/").unwrap_or(&d.mount);
    Line::from(format!(
        "{name} {}% {}",
        percent(used, d.total),
        used_of(used, d.total)
    ))
}

fn disk_panel(frame: &mut Frame, area: Rect, snap: &Snapshot) {
    let (root, external): (Vec<&Disk>, Vec<&Disk>) =
        snap.disks.iter().partition(|d| d.mount == "/");
    let mut lines: Vec<Line> = root.into_iter().map(disk_line).collect();
    lines.push(Line::from(format!("읽기 {}", rate(snap.disk_io.read))));
    lines.push(Line::from(format!("쓰기 {}", rate(snap.disk_io.write))));
    lines.extend(external.into_iter().map(disk_line));
    panel(frame, area, " DISK ", lines, None);
}

fn net_panel(frame: &mut Frame, area: Rect, snap: &Snapshot, hist: &History) {
    let lines = vec![
        Line::from(format!("받기 {}", rate(snap.net.rx))),
        Line::from(format!("보내기 {}", rate(snap.net.tx))),
    ];
    panel(
        frame,
        area,
        " NET ",
        lines,
        Some(trend(&hist.net, None, Color::Cyan)),
    );
}

fn state_label(state: RunState) -> &'static str {
    match state {
        RunState::Idle => "생성",
        RunState::Run => "실행",
        RunState::Sleep => "대기",
        RunState::Stop => "정지",
        RunState::Zombie => "좀비",
        RunState::Unknown => "?",
    }
}

fn right(text: String) -> Line<'static> {
    Line::from(text).right_aligned()
}

fn process_row(p: &Proc, selected: bool) -> Row<'static> {
    let row = match &p.readable {
        Some(d) => Row::new(vec![
            right(p.pid.to_string()),
            Line::from(p.name.clone()),
            Line::from(d.user.clone()),
            right(format!("{:.1}", d.cpu)),
            right(bytes(d.mem)),
            Line::from(state_label(d.state)),
        ]),
        None => Row::new(vec![
            right(p.pid.to_string()),
            Line::from(p.name.clone()),
            Line::from("-"),
            right("-".to_string()),
            right("-".to_string()),
            Line::from("-"),
        ])
        .style(DIM),
    };
    if selected {
        row.style(Style::new().add_modifier(Modifier::REVERSED))
    } else {
        row
    }
}

fn process_table(frame: &mut Frame, area: Rect, app: &App, snap: &Snapshot) {
    let rows = app::rows(app, snap);
    let arrow = if app.descending() { "↓" } else { "↑" };
    let mut title = format!(
        " 프로세스 {}개 · 정렬 {} {arrow}",
        rows.len(),
        app.sort.label()
    );
    let hidden = snap.procs.iter().filter(|p| p.readable.is_none()).count();
    if !app.show_unreadable && hidden > 0 {
        title.push_str(&format!(" · 조회 불가 {hidden}개 숨김"));
    }
    if !app.filter.is_empty() {
        title.push_str(&format!(" · 필터 \"{}\"", app.filter));
    }
    title.push(' ');

    let height = area.height.saturating_sub(TABLE_CHROME) as usize;
    let visible = rows.iter().skip(app.scroll).take(height);
    let header = Row::new(vec![
        right("PID".to_string()),
        Line::from("이름"),
        Line::from("사용자"),
        right("CPU%".to_string()),
        right("메모리".to_string()),
        Line::from("상태"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));
    let widths = [
        Constraint::Length(7),
        Constraint::Fill(1),
        Constraint::Length(10),
        Constraint::Length(6),
        Constraint::Length(9),
        Constraint::Length(4),
    ];
    let current = app.current(&rows);
    let table = Table::new(
        visible.map(|p| process_row(p, current == Some(p.pid))),
        widths,
    )
    .header(header)
    .block(Block::bordered().title(title));
    frame.render_widget(table, area);
}

fn status_line(app: &App) -> Line<'static> {
    if app.mode == Mode::Filter {
        return Line::from(format!("필터: {}▏  Enter 확정 · Esc 해제", app.filter));
    }
    if let Some(status) = &app.status {
        return Line::from(status.clone());
    }
    let mut hint = String::from("q 끝내기 · ? 도움말 · / 필터 · s 정렬");
    for spec in &ACTIONS {
        hint.push_str(&format!(" · {} {}", spec.key, spec.label));
    }
    Line::styled(hint, DIM)
}

fn popup(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line>, width: u16) {
    let height = (lines.len() as u16 + 2).min(area.height);
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [rect] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(title.to_string())),
        rect,
    );
}

fn confirm_popup(frame: &mut Frame, area: Rect, req: &Request) {
    let spec = req.action.spec();
    let lines = vec![
        Line::from(format!("{}({})", req.target.name, req.target.pid)),
        Line::from(format!(
            "{}({}) 신호를 보낼까요?",
            spec.label, spec.signal_name
        )),
        Line::styled("y 승인 · 그 밖의 키 취소", DIM),
    ];
    popup(frame, area, " 확인 ", lines, 44);
}

fn help_popup(frame: &mut Frame, area: Rect) {
    let key_style = Style::new().fg(Color::Yellow);
    let entry = |key: String, text: String| {
        Line::from(vec![
            Span::styled(format!("{key:<15}"), key_style),
            Span::raw(text),
        ])
    };
    let mut lines: Vec<Line> = NAV_HELP
        .iter()
        .map(|(k, t)| entry(k.to_string(), t.to_string()))
        .collect();
    lines.extend(ACTIONS.iter().map(|s| {
        let confirm = if s.confirm { ", 확인 필요" } else { "" };
        entry(
            s.key.to_string(),
            format!("{}({}){confirm}", s.label, s.signal_name),
        )
    }));
    lines.push(entry("?".to_string(), "도움말".to_string()));
    lines.push(entry("q Ctrl-C".to_string(), "끝내기".to_string()));
    lines.push(Line::styled("아무 키나 누르면 닫힙니다", DIM));
    popup(frame, area, " 도움말 ", lines, 64);
}
