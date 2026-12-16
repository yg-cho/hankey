use crate::app::{Action, Request, Target};
use crate::collect::{Disk, Pressure, Proc, ProcDetail, RunState, Snapshot};
use crate::format::{bytes, percent, percent1, ratio, si_bytes, si_rate};
use crate::history::Ring;
use crate::readings::{Battery, LinkKind, PowerSource};

pub const TOP: usize = 5;
const NAME_WIDTH: usize = 24;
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
    /// The summary panel, drawn from [`panel`].
    Panel,
    Section(&'static str),
    Process {
        target: Target,
        name: String,
        value: String,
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

pub fn rows(
    snap: &Snapshot,
    frozen: &Frozen,
    last_result: Option<&str>,
    detail_available: bool,
) -> Vec<Row> {
    let mut rows = vec![Row::Panel, Row::Separator];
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

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// SF Symbol name.
    pub icon: &'static str,
    pub title: &'static str,
    pub value: String,
    pub bar: Option<Bar>,
    /// Recent CPU busy percent, oldest first. Empty for sections without a trend line.
    pub history: Vec<u64>,
    /// Each inner list is one line of facts, laid out in columns.
    pub lines: Vec<Vec<Fact>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub fraction: f64,
    /// `None` when the level is unknown; drawn in a neutral color.
    pub level: Option<Level>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

fn fact(label: impl Into<String>, value: impl Into<String>) -> Fact {
    Fact {
        label: label.into(),
        value: value.into(),
    }
}

impl Section {
    fn new(icon: &'static str, title: &'static str, value: impl Into<String>) -> Self {
        Self {
            icon,
            title,
            value: value.into(),
            bar: None,
            history: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// The section as `label: value` lines, heading first, for accessibility clients.
    pub fn text(&self) -> String {
        let mut out = format!("{}: {}", self.title, self.value);
        for f in self.lines.iter().flatten() {
            out.push_str(&format!("\n{}: {}", f.label, f.value));
        }
        out
    }

    fn line(&mut self, facts: Vec<Fact>) {
        if !facts.is_empty() {
            self.lines.push(facts);
        }
    }
}

pub fn panel(snap: &Snapshot, cpu_history: &Ring) -> Panel {
    Panel {
        sections: vec![
            cpu_section(snap, cpu_history),
            mem_section(snap),
            storage_section(snap),
            battery_section(snap.battery.as_ref()),
            link_section(snap),
        ],
    }
}

/// CPU busy percent as the panel shows it: the tick split when known, else the sampler's total.
pub fn cpu_busy(snap: &Snapshot) -> f64 {
    snap.cpu_split
        .map_or(f64::from(snap.cpu.total), |s| s.busy())
        .clamp(0.0, 100.0)
}

fn bar(percent: f64, level: Option<Level>) -> Option<Bar> {
    Some(Bar {
        fraction: (percent / 100.0).clamp(0.0, 1.0),
        level,
    })
}

fn cpu_section(snap: &Snapshot, history: &Ring) -> Section {
    let busy = cpu_busy(snap);
    let mut s = Section::new("cpu", "CPU", percent1(busy));
    s.bar = bar(busy, Some(Level::of_cpu(busy.round() as u64)));
    s.history = history.iter().collect();
    if let Some(split) = snap.cpu_split {
        s.line(vec![
            fact("시스템", percent1(split.system)),
            fact("사용자", percent1(split.user)),
            fact("대기", percent1(split.idle)),
        ]);
    }
    let [one, five, fifteen] = snap.cpu.load;
    s.line(vec![
        fact("부하 1분", format!("{one:.2}")),
        fact("5분", format!("{five:.2}")),
        fact("15분", format!("{fifteen:.2}")),
    ]);
    s
}

fn mem_section(snap: &Snapshot) -> Section {
    let m = &snap.mem;
    let used = ratio(m.used, m.total);
    let mut s = Section::new(
        "memorychip",
        "메모리",
        used.map_or("-".to_string(), percent1),
    );
    s.bar = used.and_then(|u| bar(u, Level::of_pressure(m.pressure)));
    let pressure_percent = snap.mem_split.and_then(|s| s.pressure_percent(m.total));
    let stage = (m.pressure != Pressure::Unknown).then(|| m.pressure.label());
    let mut facts = Vec::new();
    match (pressure_percent, stage) {
        (Some(p), Some(l)) => facts.push(fact("압력", format!("{} {l}", percent1(p)))),
        (Some(p), None) => facts.push(fact("압력", percent1(p))),
        (None, Some(l)) => facts.push(fact("압력", l)),
        (None, None) => {}
    }
    if let Some(split) = snap.mem_split {
        facts.push(fact("앱", bytes(split.app)));
        facts.push(fact("와이어드", bytes(split.wired)));
        facts.push(fact("압축됨", bytes(split.compressed)));
    }
    s.lines = grid(facts);
    s
}

/// Up to three facts share a line; four make two even lines.
fn grid(facts: Vec<Fact>) -> Vec<Vec<Fact>> {
    let per_line = if facts.len() == 4 { 2 } else { 3 };
    facts.chunks(per_line).map(<[Fact]>::to_vec).collect()
}

pub fn storage_level(percent: f64) -> Level {
    if percent >= 90.0 {
        Level::High
    } else if percent >= 75.0 {
        Level::Elevated
    } else {
        Level::Normal
    }
}

fn storage_section(snap: &Snapshot) -> Section {
    let used = |d: &Disk| d.total.saturating_sub(d.available);
    let first = snap.disks.first().and_then(|d| ratio(used(d), d.total));
    let mut s = Section::new(
        "internaldrive",
        "저장 용량",
        first.map_or("-".to_string(), percent1),
    );
    s.bar = first.and_then(|p| bar(p, Some(storage_level(p))));
    let named = snap.disks.len() > 1;
    for d in &snap.disks {
        let prefix = if named {
            format!("{} ", d.name())
        } else {
            String::new()
        };
        s.line(vec![
            fact(format!("{prefix}남은 용량"), si_bytes(d.available)),
            fact(
                format!("{prefix}사용 / 전체"),
                format!("{} / {}", si_bytes(used(d)), si_bytes(d.total)),
            ),
        ]);
    }
    s
}

pub fn battery_level(charge: f64, source: Option<PowerSource>) -> Level {
    match source {
        Some(PowerSource::Adapter { .. }) => Level::Normal,
        Some(PowerSource::Battery) | None if charge <= 20.0 => Level::High,
        Some(PowerSource::Battery) | None if charge <= 40.0 => Level::Elevated,
        Some(PowerSource::Battery) | None => Level::Normal,
    }
}

fn battery_section(battery: Option<&Battery>) -> Section {
    let Some(b) = battery else {
        return Section::new("battery.0percent", "배터리", "설치되지 않음");
    };
    let icon = match b.source {
        Some(PowerSource::Adapter { charging: true }) => "battery.100percent.bolt",
        _ => "battery.75percent",
    };
    let mut s = Section::new(
        icon,
        "배터리",
        b.charge.map_or("-".to_string(), |c| format!("{c:.0}%")),
    );
    s.bar = b
        .charge
        .and_then(|c| bar(c, Some(battery_level(c, b.source))));
    let mut facts = Vec::new();
    if let Some(source) = b.source {
        facts.push(fact("전원", power_source(source)));
    }
    if let Some(h) = b.health {
        facts.push(fact("성능 최대치", percent1(h)));
    }
    if let Some(c) = b.cycles {
        facts.push(fact("사이클", c.to_string()));
    }
    if let Some(t) = b.celsius {
        facts.push(fact("온도", format!("{t:.1}°C")));
    }
    s.lines = grid(facts);
    s
}

fn power_source(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Adapter { charging: true } => "충전 중",
        PowerSource::Adapter { charging: false } => "어댑터",
        PowerSource::Battery => "배터리",
    }
}

fn link_section(snap: &Snapshot) -> Section {
    let kind = match &snap.link {
        None => "연결 없음",
        Some(l) => match l.kind {
            LinkKind::WiFi => "Wi-Fi",
            LinkKind::Ethernet => "이더넷",
            LinkKind::Other => &l.interface,
        },
    };
    let mut s = Section::new("network", "네트워크", kind);
    let mut line = vec![
        fact("↑ 업로드", si_rate(snap.net.tx)),
        fact("↓ 다운로드", si_rate(snap.net.rx)),
    ];
    if let Some(ip) = snap.link.as_ref().and_then(|l| l.ipv4) {
        line.push(fact("로컬 IP", ip.to_string()));
    }
    s.line(line);
    s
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
            name: clip(&t.name),
            value,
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
