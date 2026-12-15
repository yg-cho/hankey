//! Compares `geometry` with Spectacle's own calculation files run under the system `jsc`.
//! Skips when Spectacle or `jsc` is missing.

use jari::geometry::{self, Placement, Rect};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const CALCULATIONS_DIR: &str =
    "/Applications/Spectacle.app/Contents/Resources/Window Position Calculations";
const JSC: &str = "/System/Library/Frameworks/JavaScriptCore.framework/Versions/A/Helpers/jsc";
const HARNESS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/spectacle_harness.js");

const STARTS_PER_DISPLAY: usize = 150;
/// One Larger or Smaller step, as Spectacle's size adjuster defines it.
const RESIZE_STEP: f64 = 30.0;
const STEPS_PER_START: usize = 4;
const MIN_CASES_PER_CALCULATION: usize = 200;
const SHIM_CASES: usize = 2000;

#[derive(Clone, Copy)]
enum Calculation {
    Place(Placement),
    MoveToDisplay,
}

const CALCULATIONS: [(&str, Calculation); 16] = [
    (
        "SpectacleWindowActionLeftHalf",
        Calculation::Place(Placement::LeftHalf),
    ),
    (
        "SpectacleWindowActionRightHalf",
        Calculation::Place(Placement::RightHalf),
    ),
    (
        "SpectacleWindowActionTopHalf",
        Calculation::Place(Placement::TopHalf),
    ),
    (
        "SpectacleWindowActionBottomHalf",
        Calculation::Place(Placement::BottomHalf),
    ),
    (
        "SpectacleWindowActionUpperLeft",
        Calculation::Place(Placement::UpperLeft),
    ),
    (
        "SpectacleWindowActionUpperRight",
        Calculation::Place(Placement::UpperRight),
    ),
    (
        "SpectacleWindowActionLowerLeft",
        Calculation::Place(Placement::LowerLeft),
    ),
    (
        "SpectacleWindowActionLowerRight",
        Calculation::Place(Placement::LowerRight),
    ),
    (
        "SpectacleWindowActionNextThird",
        Calculation::Place(Placement::NextThird),
    ),
    (
        "SpectacleWindowActionPreviousThird",
        Calculation::Place(Placement::PreviousThird),
    ),
    (
        "SpectacleWindowActionFullscreen",
        Calculation::Place(Placement::Fullscreen),
    ),
    (
        "SpectacleWindowActionCenter",
        Calculation::Place(Placement::Center),
    ),
    (
        "SpectacleWindowActionLarger",
        Calculation::Place(Placement::Larger),
    ),
    (
        "SpectacleWindowActionSmaller",
        Calculation::Place(Placement::Smaller),
    ),
    (
        "SpectacleWindowActionNextDisplay",
        Calculation::MoveToDisplay,
    ),
    (
        "SpectacleWindowActionPreviousDisplay",
        Calculation::MoveToDisplay,
    ),
];

/// Visible frames that exercise odd and fractional lengths and negative origins.
const FIXED_VISIBLE_FRAMES: [Rect; 3] = [
    Rect {
        x: 0.0,
        y: 0.0,
        w: 1471.0,
        h: 875.0,
    },
    Rect {
        x: 1471.0,
        y: -300.0,
        w: 2560.0,
        h: 1415.0,
    },
    Rect {
        x: -1919.0,
        y: 120.5,
        w: 1919.0,
        h: 1056.5,
    },
];

/// xorshift64*: a fixed seed keeps failures reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    /// A value in `[lo, hi)` on a half-point grid.
    fn half_points(&mut self, lo: f64, hi: f64) -> f64 {
        ((lo + self.unit() * (hi - lo)) * 2.0).floor() / 2.0
    }
}

fn tools_present() -> bool {
    for path in [CALCULATIONS_DIR, JSC] {
        if !Path::new(path).exists() {
            eprintln!("skipped: {path} not found");
            return false;
        }
    }
    true
}

fn calculation_files() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(CALCULATIONS_DIR)
        .expect("read calculations dir")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".js"))
        .collect();
    files.sort();
    files
}

fn scratch_file(name: &str, contents: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jari-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    let path = dir.join(name);
    std::fs::write(&path, contents).expect("write scratch file");
    path
}

fn run_harness(mode: &str, input: &Path) -> String {
    let out = Command::new(JSC)
        .arg(HARNESS)
        .arg("--")
        .arg(mode)
        .arg(input)
        .arg(CALCULATIONS_DIR)
        .args(calculation_files())
        .output()
        .expect("run jsc");
    assert!(
        out.status.success(),
        "jsc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 from jsc")
}

/// A side length, often one the rules treat specially: the whole side, a half, a third,
/// two thirds, or one resize step above a quarter, half the time nudged by up to a point.
fn side(rng: &mut Rng, full: f64) -> f64 {
    let special = [
        full,
        (full / 2.0).floor(),
        (full / 3.0).floor(),
        (full * 2.0 / 3.0).floor(),
        (full / 4.0).floor() + RESIZE_STEP,
    ];
    if rng.chance(0.3) {
        let pick = special[(rng.next() % special.len() as u64) as usize];
        if rng.chance(0.5) {
            pick
        } else {
            pick + rng.half_points(-1.0, 1.5)
        }
    } else {
        rng.half_points(40.0, full * 1.1)
    }
}

/// A window somewhere around `v`, often snapped near an edge so the edge rules run, and
/// sometimes filling `v` give or take a few points.
fn start_rect(rng: &mut Rng, v: Rect) -> Rect {
    if rng.chance(0.1) {
        let mut nudge = || rng.half_points(-6.0, 6.5);
        let (left, bottom, right, top) = (nudge(), nudge(), nudge(), nudge());
        return Rect {
            x: v.x + left,
            y: v.y + bottom,
            w: v.w - left + right,
            h: v.h - bottom + top,
        };
    }
    let w = side(rng, v.w);
    let h = side(rng, v.h);
    let mut x = rng.half_points(v.x - v.w * 0.2, v.max_x());
    let mut y = rng.half_points(v.y - v.h * 0.2, v.max_y());
    if rng.chance(0.25) {
        x = v.x + rng.half_points(-6.0, 6.0);
    } else if rng.chance(0.25) {
        x = v.max_x() - w + rng.half_points(-6.0, 6.0);
    }
    if rng.chance(0.25) {
        y = v.y + rng.half_points(-6.0, 6.0);
    } else if rng.chance(0.25) {
        y = v.max_y() - h + rng.half_points(-6.0, 6.0);
    }
    Rect { x, y, w, h }
}

/// Nudges between chained steps: often none, so repeat cycles run; otherwise sized to
/// land on either side of the one-point centering and five-point edge tolerances.
fn jitter(rng: &mut Rng) -> [f64; 4] {
    if rng.chance(0.5) {
        return [0.0; 4];
    }
    let reach = if rng.chance(0.7) { 2.0 } else { 6.0 };
    std::array::from_fn(|_| rng.half_points(-reach, reach + 0.5))
}

fn push_rect(line: &mut String, r: Rect) {
    write!(line, " {} {} {} {}", r.x, r.y, r.w, r.h).unwrap();
}

struct Case {
    calculation: Calculation,
    name: &'static str,
    dest: Rect,
}

fn build_cases(visible_frames: &[Rect]) -> (Vec<Case>, String) {
    let mut rng = Rng(0x6A61_7269_0000_0001);
    let mut cases = Vec::new();
    let mut input = String::new();
    for (name, calculation) in CALCULATIONS {
        for (s, &source) in visible_frames.iter().enumerate() {
            for (d, &dest) in visible_frames.iter().enumerate() {
                let is_display_move = matches!(calculation, Calculation::MoveToDisplay);
                if is_display_move == (s == d) {
                    continue;
                }
                for _ in 0..STARTS_PER_DISPLAY {
                    let start = start_rect(&mut rng, source);
                    write!(input, "{} {}", cases.len(), name).unwrap();
                    push_rect(&mut input, source);
                    push_rect(&mut input, dest);
                    push_rect(&mut input, start);
                    write!(input, " {STEPS_PER_START}").unwrap();
                    for _ in 0..STEPS_PER_START {
                        for n in jitter(&mut rng) {
                            write!(input, " {n}").unwrap();
                        }
                    }
                    input.push('\n');
                    cases.push(Case {
                        calculation,
                        name,
                        dest,
                    });
                }
            }
        }
    }
    (cases, input)
}

fn numbers(fields: &[&str]) -> Vec<f64> {
    fields
        .iter()
        .map(|f| f.parse().expect("number from jsc"))
        .collect()
}

fn rect_at(n: &[f64], at: usize) -> Rect {
    Rect {
        x: n[at],
        y: n[at + 1],
        w: n[at + 2],
        h: n[at + 3],
    }
}

/// The visible frames `jari screens` reports for the connected displays, then the fixed
/// ones.
fn visible_frames() -> Vec<Rect> {
    let out = Command::new(env!("CARGO_BIN_EXE_jari"))
        .arg("screens")
        .output()
        .expect("run jari screens");
    let mut frames: Vec<Rect> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            let at = fields.iter().position(|f| *f == "visible")? + 1;
            Some(rect_at(&numbers(fields.get(at..at + 4)?), 0))
        })
        .collect();
    eprintln!("connected displays: {}", frames.len());
    frames.extend(FIXED_VISIBLE_FRAMES);
    frames
}

#[test]
fn geometry_matches_spectacle_javascript() {
    if !tools_present() {
        return;
    }
    let frames = visible_frames();
    let (cases, input) = build_cases(&frames);
    let output = run_harness("cases", &scratch_file("cases.txt", &input));
    let mut lines = output.lines();

    let registered: Vec<&str> = lines
        .next()
        .and_then(|l| l.strip_prefix("registered "))
        .expect("registered line")
        .split(' ')
        .collect();
    for (name, _) in CALCULATIONS {
        assert!(
            registered.contains(&name),
            "{name} not registered by Spectacle's files"
        );
    }

    let mut checked: HashMap<&str, usize> = HashMap::new();
    let mut mismatches = Vec::new();
    for line in lines {
        let fields: Vec<&str> = line.split(' ').collect();
        let case = &cases[fields[0].parse::<usize>().expect("case id")];
        let n = numbers(&fields[2..]);
        let (window, expected) = (rect_at(&n, 0), rect_at(&n, 4));
        let actual = match case.calculation {
            Calculation::Place(p) => geometry::place(p, window, case.dest),
            Calculation::MoveToDisplay => geometry::move_to_display(window, case.dest),
        };
        if actual != expected {
            mismatches.push(format!(
                "{} window {window:?} on {:?}: spectacle {expected:?}, jari {actual:?}",
                case.name, case.dest
            ));
        }
        *checked.entry(case.name).or_default() += 1;
    }

    let total: usize = checked.values().sum();
    eprintln!(
        "parity: {total} cases over {} visible frames, {} calculations",
        frames.len(),
        checked.len()
    );
    for (name, _) in CALCULATIONS {
        let count = checked.get(name).copied().unwrap_or(0);
        eprintln!("  {name}: {count}");
        assert!(
            count >= MIN_CASES_PER_CALCULATION,
            "{name}: only {count} cases"
        );
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first: {:#?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(10)]
    );
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGRectContainsRect(rect1: CGRect, rect2: CGRect) -> bool;
    fn CGRectGetMidX(rect: CGRect) -> f64;
    fn CGRectGetMidY(rect: CGRect) -> f64;
    fn CGRectGetMaxX(rect: CGRect) -> f64;
    fn CGRectGetMaxY(rect: CGRect) -> f64;
}

/// The harness's stand-ins for the CoreGraphics bridge agree with CoreGraphics itself.
#[test]
fn javascript_shims_match_core_graphics() {
    if !tools_present() {
        return;
    }
    let mut rng = Rng(0x6A61_7269_0000_0002);
    let mut pairs = Vec::new();
    let mut input = String::new();
    for _ in 0..SHIM_CASES {
        let a = CGRect {
            x: rng.half_points(-2000.0, 2000.0),
            y: rng.half_points(-2000.0, 2000.0),
            w: rng.half_points(1.0, 2000.0),
            h: rng.half_points(1.0, 2000.0),
        };
        let mut edge = || rng.half_points(-1.0, 1.5);
        let (left, bottom, right, top) = (edge(), edge(), edge(), edge());
        let b = CGRect {
            x: a.x + left,
            y: a.y + bottom,
            w: (a.w - left + right).max(0.5),
            h: (a.h - bottom + top).max(0.5),
        };
        writeln!(
            input,
            "{} {} {} {} {} {} {} {}",
            a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h
        )
        .unwrap();
        pairs.push((a, b));
    }
    let output = run_harness("shim", &scratch_file("shim.txt", &input));
    let mut contained = 0;
    for ((a, b), line) in pairs.iter().zip(output.lines()) {
        let n = numbers(&line.split(' ').collect::<Vec<_>>());
        // SAFETY: plain value functions over CGRect structs.
        let cg = unsafe {
            [
                f64::from(u8::from(CGRectContainsRect(*a, *b))),
                CGRectGetMidX(*a),
                CGRectGetMidY(*a),
                CGRectGetMaxX(*a),
                CGRectGetMaxY(*a),
            ]
        };
        assert_eq!(
            n,
            cg,
            "rects {:?} {:?}",
            (a.x, a.y, a.w, a.h),
            (b.x, b.y, b.w, b.h)
        );
        contained += usize::from(n[0] == 1.0);
    }
    assert_eq!(output.lines().count(), SHIM_CASES);
    assert!(
        contained > 0 && contained < SHIM_CASES,
        "both outcomes covered"
    );
}
