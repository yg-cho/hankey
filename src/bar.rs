use crate::app::{Action, Request, Target};
use crate::collect::{Disk, Pressure, Proc, ProcDetail, RunState, Snapshot};
use crate::format::{bytes, percent, percent1, ratio, si_bytes, si_rate};
use crate::readings::{Battery, LinkKind, PowerSource};

pub const TOP: usize = 5;
const GAUGE_CELLS: usize = 10;
const NAME_WIDTH: usize = 18;
const FIGURE_SPACE: char = '\u{2007}';

pub const CPU_TOP: &str = "CPU 상위";
pub const MEM_TOP: &str = "메모리 상위";
pub const STOPPED: &str = "일시 정지됨";
pub const STYLE_MENU: &str = "메뉴바 표시";
pub const OPEN_DETAIL: &str = "터미널에서 자세히 보기";
pub const QUIT: &str = "종료";
pub const GONE: &str = "종료됨";

const TOP_ACTIONS: [Action; 4] = [
    Action::Terminate,
    Action::Kill,
    Action::Suspend,
    Action::Resume,
];
const STOPPED_ACTIONS: [Action; 3] = [Action::Resume, Action::Terminate, Action::Kill];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuState {
    Closed,
    Open(Frozen),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frozen {
    pub cpu_top: Vec<Target>,
    pub mem_top: Vec<Target>,
    pub stopped: Vec<Target>,
}

impl Frozen {
    pub fn pick(snap: &Snapshot) -> Self {
        Self {
            cpu_top: top(snap, |_| true, |d| f64::from(d.cpu)),
            mem_top: top(snap, |_| true, |d| d.mem as f64),
            stopped: top(snap, |d| d.state == RunState::Stop, |d| d.mem as f64),
        }
    }
}

fn top(
    snap: &Snapshot,
    keep: impl Fn(&ProcDetail) -> bool,
    rank: impl Fn(&ProcDetail) -> f64,
) -> Vec<Target> {
    let mut procs: Vec<(&Proc, &ProcDetail)> = snap
        .procs
        .iter()
        .filter_map(|p| Some((p, p.readable.as_ref()?)))
        .filter(|(_, d)| keep(d))
        .collect();
    procs.sort_by(|a, b| rank(b.1).total_cmp(&rank(a.1)).then(a.0.pid.cmp(&b.0.pid)));
    procs
        .into_iter()
        .take(TOP)
        .map(|(p, d)| Target {
            pid: p.pid,
            start_time: d.start_time,
            name: p.name.clone(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionItem {
    pub title: String,
    pub confirm: Option<String>,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Summary(String),
    Detail(String),
    Section(&'static str),
    Process {
        target: Target,
        title: String,
        actions: Vec<ActionItem>,
    },
    LastResult(String),
    StyleMenu,
    OpenDetail,
    Quit,
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleStyle {
    Bars,
    Numbers,
    Text,
}

impl TitleStyle {
    pub const ALL: [TitleStyle; 3] = [Self::Bars, Self::Numbers, Self::Text];

    pub fn key(self) -> &'static str {
        match self {
            Self::Bars => "bars",
            Self::Numbers => "numbers",
            Self::Text => "text",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bars => "막대",
            Self::Numbers => "숫자",
            Self::Text => "글자",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    Elevated,
    High,
}

impl Level {
    fn of_cpu(percent: u64) -> Self {
        match percent {
            0..50 => Self::Normal,
            50..80 => Self::Elevated,
            _ => Self::High,
        }
    }

    fn of_pressure(pressure: Pressure) -> Option<Self> {
        match pressure {
            Pressure::Normal => Some(Self::Normal),
            Pressure::Warn => Some(Self::Elevated),
            Pressure::Critical => Some(Self::High),
            Pressure::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub level: Option<Level>,
}

impl Segment {
    fn new(text: impl Into<String>, level: Option<Level>) -> Self {
        Self {
            text: text.into(),
            level,
        }
    }
}

const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const THIN_SPACE: &str = "\u{2009}";

pub fn title(snap: &Snapshot, style: TitleStyle) -> Vec<Segment> {
    let cpu = cpu_percent(snap);
    let mem = percent(snap.mem.used, snap.mem.total);
    let cpu_level = Some(Level::of_cpu(cpu));
    let mem_level = Level::of_pressure(snap.mem.pressure);
    match style {
        TitleStyle::Bars => vec![
            Segment::new(block(cpu), cpu_level),
            Segment::new(THIN_SPACE, None),
            Segment::new(block(mem), mem_level),
        ],
        TitleStyle::Numbers => vec![
            Segment::new(two_digit_width(cpu), cpu_level),
            Segment::new(" ", None),
            Segment::new(two_digit_width(mem), mem_level),
        ],
        TitleStyle::Text => {
            let alert = match snap.mem.pressure {
                Pressure::Warn | Pressure::Critical => "!",
                Pressure::Normal | Pressure::Unknown => "",
            };
            let text = format!(
                "{alert}CPU {}%  MEM {}%",
                two_digit_width(cpu),
                two_digit_width(mem)
            );
            vec![Segment::new(text, None)]
        }
    }
}

fn block(percent: u64) -> String {
    let step = (percent.min(100) as usize * BLOCKS.len() / 100).min(BLOCKS.len() - 1);
    BLOCKS[step].to_string()
}

fn cpu_percent(snap: &Snapshot) -> u64 {
    snap.cpu.total.clamp(0.0, 100.0).round() as u64
}

fn two_digit_width(n: u64) -> String {
    if n < 10 {
        format!("{FIGURE_SPACE}{n}")
    } else {
        n.to_string()
    }
}

pub fn gauge(fraction: f64, cells: usize) -> String {
    let filled = (fraction.clamp(0.0, 1.0) * cells as f64).round() as usize;
    "▇".repeat(filled) + &"▁".repeat(cells - filled)
}

pub fn rows(
    snap: &Snapshot,
    frozen: &Frozen,
    last_result: Option<&str>,
    detail_available: bool,
) -> Vec<Row> {
    let mut rows = summary(snap);
    rows.push(Row::Separator);
    section(
        &mut rows,
        snap,
        CPU_TOP,
        &frozen.cpu_top,
        cpu_value,
        &TOP_ACTIONS,
    );
    section(
        &mut rows,
        snap,
        MEM_TOP,
        &frozen.mem_top,
        mem_value,
        &TOP_ACTIONS,
    );
    if !frozen.stopped.is_empty() {
        section(
            &mut rows,
            snap,
            STOPPED,
            &frozen.stopped,
            mem_value,
            &STOPPED_ACTIONS,
        );
    }
    if let Some(text) = last_result {
        rows.push(Row::LastResult(format!("최근 동작: {text}")));
    }
    rows.push(Row::Separator);
    rows.push(Row::StyleMenu);
    if detail_available {
        rows.push(Row::OpenDetail);
    }
    rows.push(Row::Quit);
    rows
}

/// Five sections, each a heading row and its indented detail rows.
pub fn summary(snap: &Snapshot) -> Vec<Row> {
    let mut rows = Vec::new();
    cpu_section(&mut rows, snap);
    mem_section(&mut rows, snap);
    storage_section(&mut rows, snap);
    battery_section(&mut rows, snap.battery.as_ref());
    link_section(&mut rows, snap);
    rows
}

fn heading(label: &str, percent: Option<f64>) -> Row {
    Row::Summary(match percent {
        Some(p) => format!(
            "{label}: {}  {}",
            percent1(p),
            gauge(p / 100.0, GAUGE_CELLS)
        ),
        None => label.to_string(),
    })
}

fn detail(label: &str, value: impl std::fmt::Display) -> Row {
    Row::Detail(format!("{label}: {value}"))
}

fn cpu_section(rows: &mut Vec<Row>, snap: &Snapshot) {
    let split = snap.cpu_split;
    let busy = split.map_or(f64::from(snap.cpu.total), |s| s.busy());
    rows.push(heading("CPU", Some(busy.clamp(0.0, 100.0))));
    if let Some(s) = split {
        rows.push(detail("시스템", percent1(s.system)));
        rows.push(detail("사용자", percent1(s.user)));
        rows.push(detail("대기", percent1(s.idle)));
    }
    let [one, five, fifteen] = snap.cpu.load;
    rows.push(detail("부하", format!("{one:.2} {five:.2} {fifteen:.2}")));
}

fn mem_section(rows: &mut Vec<Row>, snap: &Snapshot) {
    let m = &snap.mem;
    rows.push(heading("메모리", ratio(m.used, m.total)));
    let pressure_percent = snap.mem_split.and_then(|s| s.pressure_percent(m.total));
    let level = (m.pressure != Pressure::Unknown).then(|| m.pressure.label());
    match (pressure_percent, level) {
        (Some(p), Some(l)) => rows.push(detail("압력", format!("{} ({l})", percent1(p)))),
        (Some(p), None) => rows.push(detail("압력", percent1(p))),
        (None, Some(l)) => rows.push(detail("압력", l)),
        (None, None) => {}
    }
    if let Some(s) = snap.mem_split {
        rows.push(detail("앱 메모리", bytes(s.app)));
        rows.push(detail("와이어드 메모리", bytes(s.wired)));
        rows.push(detail("압축됨", bytes(s.compressed)));
    }
}

fn storage_section(rows: &mut Vec<Row>, snap: &Snapshot) {
    let Some(first) = snap.disks.first() else {
        return;
    };
    let used = |d: &Disk| d.total.saturating_sub(d.available);
    rows.push(heading("저장 용량", ratio(used(first), first.total)));
    let named = snap.disks.len() > 1;
    for d in &snap.disks {
        let amount = format!("{} / {}", si_bytes(used(d)), si_bytes(d.total));
        rows.push(Row::Detail(if named {
            format!("{}: {amount}", d.name())
        } else {
            amount
        }));
    }
}

fn battery_section(rows: &mut Vec<Row>, battery: Option<&Battery>) {
    let Some(b) = battery else {
        rows.push(Row::Summary("배터리: 설치되지 않음".to_string()));
        return;
    };
    rows.push(heading("배터리", b.charge));
    if let Some(source) = b.source {
        rows.push(detail("전원 공급원", power_source(source)));
    }
    if let Some(h) = b.health {
        rows.push(detail("성능 최대치", percent1(h)));
    }
    if let Some(c) = b.cycles {
        rows.push(detail("사이클 수", c));
    }
    if let Some(t) = b.celsius {
        rows.push(detail("온도", format!("{t:.1}°C")));
    }
}

fn power_source(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Adapter { charging: true } => "전원 어댑터 (충전 중)",
        PowerSource::Adapter { charging: false } => "전원 어댑터",
        PowerSource::Battery => "배터리",
    }
}

fn link_section(rows: &mut Vec<Row>, snap: &Snapshot) {
    let kind = match &snap.link {
        None => "연결 없음",
        Some(l) => match l.kind {
            LinkKind::WiFi => "Wi-Fi",
            LinkKind::Ethernet => "이더넷",
            LinkKind::Other => &l.interface,
        },
    };
    rows.push(Row::Summary(format!("네트워크: {kind}")));
    if let Some(ip) = snap.link.as_ref().and_then(|l| l.ipv4) {
        rows.push(detail("로컬 IP", ip));
    }
    rows.push(detail("업로드", si_rate(snap.net.tx)));
    rows.push(detail("다운로드", si_rate(snap.net.rx)));
}

/// Whether `b` can reuse the menu items built for `a`: same kinds of rows
/// in the same places, and the same process behind each process row.
pub fn same_shape(a: &[Row], b: &[Row]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (Row::Process { target: x, .. }, Row::Process { target: y, .. }) => x == y,
            (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
        })
}

fn cpu_value(d: &ProcDetail) -> String {
    format!("{:.1}%", d.cpu)
}

fn mem_value(d: &ProcDetail) -> String {
    bytes(d.mem)
}

fn section(
    rows: &mut Vec<Row>,
    snap: &Snapshot,
    name: &'static str,
    targets: &[Target],
    value: fn(&ProcDetail) -> String,
    actions: &[Action],
) {
    rows.push(Row::Section(name));
    rows.extend(targets.iter().map(|t| {
        let value = current(snap, t).map_or_else(|| GONE.to_string(), value);
        Row::Process {
            target: t.clone(),
            title: format!("{:<NAME_WIDTH$} {value:>9}", clip(&t.name)),
            actions: actions.iter().map(|&a| action_item(t, a)).collect(),
        }
    }));
}

fn current<'a>(snap: &'a Snapshot, t: &Target) -> Option<&'a ProcDetail> {
    snap.procs
        .iter()
        .filter(|p| p.pid == t.pid)
        .find_map(|p| p.readable.as_ref())
        .filter(|d| d.start_time == t.start_time)
}

fn clip(name: &str) -> String {
    if name.chars().count() <= NAME_WIDTH {
        name.to_string()
    } else {
        name.chars().take(NAME_WIDTH - 1).chain(['…']).collect()
    }
}

fn action_item(t: &Target, action: Action) -> ActionItem {
    let spec = action.spec();
    ActionItem {
        title: format!("{} · {} ({})", spec.label, t.name, t.pid),
        confirm: spec
            .confirm
            .then(|| format!("{} ({}) {} 확인", t.name, t.pid, spec.label)),
        request: Request {
            target: t.clone(),
            action,
        },
    }
}
