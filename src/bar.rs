use crate::app::{Action, Request, Target};
use crate::collect::{Pressure, Proc, ProcDetail, RunState, Snapshot};
use crate::format::{bytes, percent, rate, used_of};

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
    let mut rows: Vec<Row> = summary(snap).into_iter().map(Row::Summary).collect();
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

fn summary(snap: &Snapshot) -> [String; 4] {
    let [one, five, fifteen] = snap.cpu.load;
    let cpu = cpu_percent(snap);
    let m = &snap.mem;
    let mem = percent(m.used, m.total);
    let disks = if snap.disks.is_empty() {
        "-".to_string()
    } else {
        snap.disks
            .iter()
            .map(|d| {
                format!(
                    "{} {}% 남음 {}",
                    d.name(),
                    percent(d.total.saturating_sub(d.available), d.total),
                    bytes(d.available)
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    [
        format!(
            "CPU {cpu:>3}%  {}  부하 {one:.2} {five:.2} {fifteen:.2}",
            gauge(cpu as f64 / 100.0, GAUGE_CELLS)
        ),
        format!(
            "메모리 {mem:>3}%  {}  {}  압력 {}",
            gauge(mem as f64 / 100.0, GAUGE_CELLS),
            used_of(m.used, m.total),
            m.pressure.label()
        ),
        format!("디스크 {disks}"),
        format!(
            "네트워크 받기 {}  보내기 {}",
            rate(snap.net.rx),
            rate(snap.net.tx)
        ),
    ]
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
