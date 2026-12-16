use jari::action::{self, Action, ActionSpec, HistoryStep};
use jari::ax::{self, AxError, Target};
use jari::bar;
use jari::config::{self, Origin, Shortcut};
use jari::geometry::{self, Rect};
use jari::history::History;
use jari::hotkeys::{self, Event};
use jari::screens;
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

const USAGE: &str = "\
usage:
  jari run [--pid <PID>] [--config <path>] [--faceless]
                                             단축키 대기, 메뉴바 항목 표시
  jari do <action>... [--pid <PID>]          동작을 차례로 실행 후 종료
  jari frame [--pid <PID>]                   대상 창 위치 · 크기(Cocoa 좌표)
  jari screens                               디스플레이별 영역(Cocoa 좌표)
  jari check                                 손쉬운 사용 권한 상태

--pid: 맨 앞 창 대신 그 프로세스의 창을 대상으로 함
--config: 기본 설정 파일 대신 그 파일의 단축키 사용
--faceless: 메뉴바 항목 없이 실행

actions:";

const PERMISSION_PRESENT: &str = "손쉬운 사용 권한 있음";
const PERMISSION_HELP: &str = "손쉬운 사용 권한 없음: 시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 jari(또는 jari 를 실행한 터미널) 허용 필요";

const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

enum ConfigChoice {
    DefaultLocation,
    File(PathBuf),
}

enum Command {
    Check,
    Screens,
    Frame(Target),
    Do {
        actions: Vec<&'static ActionSpec>,
        target: Target,
    },
    Run {
        target: Target,
        config: ConfigChoice,
        faceless: bool,
    },
    Help,
    Version,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let Some(name) = args.next() else {
        return Ok(Command::Help);
    };
    let mut target = Target::Frontmost;
    let mut config = ConfigChoice::DefaultLocation;
    let mut faceless = false;
    let mut positional = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pid" => {
                let pid = args.next().ok_or("--pid 뒤에 PID 필요")?;
                let pid = pid.parse().map_err(|_| format!("PID 아님: {pid}"))?;
                target = Target::Process(pid);
            }
            "--config" => {
                let path = args.next().ok_or("--config 뒤에 경로 필요")?;
                config = ConfigChoice::File(PathBuf::from(path));
            }
            "--faceless" => faceless = true,
            _ if arg.starts_with('-') => return Err(format!("알 수 없는 옵션 {arg}")),
            _ => positional.push(arg),
        }
    }
    let takes_target = matches!(name.as_str(), "frame" | "do" | "run");
    if !takes_target && target != Target::Frontmost {
        return Err(format!("{name} 은 --pid 를 받지 않음"));
    }
    if name != "run" && matches!(config, ConfigChoice::File(_)) {
        return Err(format!("{name} 은 --config 를 받지 않음"));
    }
    if name != "run" && faceless {
        return Err(format!("{name} 은 --faceless 를 받지 않음"));
    }
    let no_positional = |command: Command| {
        if positional.is_empty() {
            Ok(command)
        } else {
            Err(format!("{name}: 남는 인자 {}", positional.join(" ")))
        }
    };
    match name.as_str() {
        "check" => no_positional(Command::Check),
        "screens" => no_positional(Command::Screens),
        "frame" => no_positional(Command::Frame(target)),
        "run" => no_positional(Command::Run {
            target,
            config,
            faceless,
        }),
        "do" => {
            if positional.is_empty() {
                return Err("do: 동작 이름 필요".into());
            }
            let actions = positional
                .iter()
                .map(|a| action::by_cli_name(a).ok_or(format!("알 수 없는 동작 {a}")))
                .collect::<Result<_, _>>()?;
            Ok(Command::Do { actions, target })
        }
        "help" | "--help" | "-h" => Ok(Command::Help),
        "version" | "--version" | "-V" => Ok(Command::Version),
        _ => Err(format!("알 수 없는 명령 {name}")),
    }
}

fn usage() -> String {
    let mut text = USAGE.to_string();
    for spec in &action::ACTIONS {
        text.push_str(&format!(
            "\n  {:<17} {:<22} {}",
            spec.cli_name, spec.config_name, spec.default_binding
        ));
    }
    text
}

#[derive(Debug)]
enum MoveError {
    NoPermission,
    Ax(AxError),
    FullScreen,
    NoDisplays,
    OneDisplay,
    NoHistory(HistoryStep),
}

impl From<AxError> for MoveError {
    fn from(e: AxError) -> MoveError {
        MoveError::Ax(e)
    }
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MoveError::NoPermission => write!(f, "손쉬운 사용 권한 없음"),
            MoveError::Ax(e) => e.fmt(f),
            MoveError::FullScreen => write!(f, "전체 화면 모드 창은 옮기지 않음"),
            MoveError::NoDisplays => write!(f, "디스플레이 없음"),
            MoveError::OneDisplay => write!(f, "옮겨 갈 다른 디스플레이 없음"),
            MoveError::NoHistory(HistoryStep::Undo) => write!(f, "되돌릴 이동 없음"),
            MoveError::NoHistory(HistoryStep::Redo) => write!(f, "다시 실행할 이동 없음"),
        }
    }
}

enum Outcome {
    Moved(Rect),
    AlreadyThere,
}

struct Mover {
    mtm: MainThreadMarker,
    target: Target,
    history: History<ax::Window>,
}

impl Mover {
    fn new(mtm: MainThreadMarker, target: Target) -> Mover {
        Mover {
            mtm,
            target,
            history: History::default(),
        }
    }

    fn perform(&mut self, action: Action) -> Result<Outcome, MoveError> {
        autoreleasepool(|_| self.perform_in_pool(action))
    }

    fn perform_in_pool(&mut self, action: Action) -> Result<Outcome, MoveError> {
        let window = ax::window(self.target)?;
        if window.is_full_screen() {
            return Err(MoveError::FullScreen);
        }
        let displays = screens::displays(self.mtm);
        let primary_height = displays.first().ok_or(MoveError::NoDisplays)?.frame.h;
        let frames: Vec<Rect> = displays.iter().map(|d| d.frame).collect();
        let current = screens::to_cocoa(window.frame()?, primary_height);
        let source = geometry::display_index(current, &frames);
        let goal = match action {
            Action::Place(placement) => {
                geometry::place(placement, current, displays[source].visible)
            }
            Action::MoveToDisplay(direction) => {
                let dest = geometry::neighbor(source, displays.len(), direction)
                    .ok_or(MoveError::OneDisplay)?;
                geometry::move_to_display(current, displays[dest].visible)
            }
            Action::History(step) => self
                .history
                .step(&window, step, current)
                .ok_or(MoveError::NoHistory(step))?,
        };
        if goal == current {
            return Ok(Outcome::AlreadyThere);
        }
        window.set_frame(screens::to_ax(goal, primary_height))?;
        let mut moved = screens::to_cocoa(window.frame()?, primary_height);
        if moved != goal {
            let visible = displays[geometry::display_index(goal, &frames)].visible;
            let inside = geometry::shift_inside(moved, visible);
            if inside != moved {
                let at = screens::to_ax(inside, primary_height);
                window.set_position(at.x, at.y)?;
                moved = inside;
            }
        }
        if !matches!(action, Action::History(_)) {
            self.history.record(window, current);
        }
        Ok(Outcome::Moved(moved))
    }
}

fn press(
    trusted: bool,
    name: &str,
    perform: impl FnOnce() -> Result<Outcome, MoveError>,
) -> String {
    let result = if trusted {
        perform()
    } else {
        Err(MoveError::NoPermission)
    };
    match result {
        Ok(Outcome::Moved(r)) => format!("{name} {}", show(r)),
        Ok(Outcome::AlreadyThere) => format!("{name} 그대로"),
        Err(e) => format!("{name} 실패: {e}"),
    }
}

fn without_negative_zero(v: f64) -> f64 {
    v + 0.0
}

fn show(r: Rect) -> String {
    let n = without_negative_zero;
    format!("{} {} {} {}", n(r.x), n(r.y), n(r.w), n(r.h))
}

fn fail(message: impl fmt::Display) -> ExitCode {
    eprintln!("jari: {message}");
    ExitCode::from(EXIT_FAILURE)
}

fn require_permission() -> Result<(), ExitCode> {
    if ax::is_trusted() {
        Ok(())
    } else {
        eprintln!("{PERMISSION_HELP}");
        Err(ExitCode::from(EXIT_FAILURE))
    }
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("main runs on the main thread")
}

fn load_shortcuts(choice: ConfigChoice) -> Result<(Vec<Shortcut>, Origin), ExitCode> {
    match choice {
        ConfigChoice::File(path) => config::load_file(&path)
            .map(|shortcuts| (shortcuts, Origin::File(path)))
            .map_err(fail),
        ConfigChoice::DefaultLocation => {
            let home = std::env::var_os("HOME").ok_or_else(|| fail("HOME 미설정"))?;
            let (own, spectacle) = config::default_paths(Path::new(&home));
            config::load_or_import(&own, &spectacle).map_err(fail)
        }
    }
}

fn describe(origin: &Origin) -> String {
    match origin {
        Origin::File(path) => path.display().to_string(),
        Origin::ImportedFromSpectacle { from, to } => {
            format!("{} 에서 가져와 {} 생성", from.display(), to.display())
        }
        Origin::Defaults => "기본값(설정 파일 없음)".into(),
    }
}

fn listen(target: Target, choice: ConfigChoice, faceless: bool) -> Result<(), ExitCode> {
    let (shortcuts, origin) = load_shortcuts(choice)?;
    let mtm = main_thread();
    let mover = RefCell::new(Mover::new(mtm, target));
    let perform: bar::Perform = Rc::new(move |spec: &'static ActionSpec| {
        println!(
            "{}",
            press(ax::is_trusted(), spec.config_name, || {
                mover.borrow_mut().perform(spec.action)
            })
        );
    });
    let app = NSApplication::sharedApplication(mtm);
    let _bar = if faceless {
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        None
    } else {
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let config = origin.file().map(Path::to_path_buf);
        Some(bar::show(mtm, &shortcuts, config, perform.clone()))
    };
    let origin = describe(&origin);
    let mut on_event = |event: Event| match event {
        Event::Refused(shortcut, status) => eprintln!(
            "jari: {} {} 등록 실패 (OSStatus {status})",
            shortcut.spec.config_name, shortcut.binding
        ),
        Event::Registered(count) => println!("단축키 {count}개 등록, 대기 중 ({origin})"),
        Event::Pressed(shortcut) => perform(shortcut.spec),
    };
    hotkeys::listen(mtm, &shortcuts, &mut on_event).map_err(fail)
}

fn run(command: Command) -> Result<(), ExitCode> {
    match command {
        Command::Help => println!("{}", usage()),
        Command::Version => println!("jari {}", env!("CARGO_PKG_VERSION")),
        Command::Check => {
            require_permission()?;
            println!("{PERMISSION_PRESENT}");
        }
        Command::Screens => {
            for (i, d) in screens::displays(main_thread()).iter().enumerate() {
                println!("{i} frame {} visible {}", show(d.frame), show(d.visible));
            }
        }
        Command::Frame(target) => {
            require_permission()?;
            let displays = screens::displays(main_thread());
            let primary_height = displays.first().map_or(0.0, |d| d.frame.h);
            let frame = ax::window(target).and_then(|w| w.frame()).map_err(fail)?;
            println!("{}", show(screens::to_cocoa(frame, primary_height)));
        }
        Command::Do { actions, target } => {
            require_permission()?;
            let mut mover = Mover::new(main_thread(), target);
            for spec in actions {
                mover
                    .perform(spec.action)
                    .map_err(|e| fail(format!("{}: {e}", spec.cli_name)))?;
            }
        }
        Command::Run {
            target,
            config,
            faceless,
        } => {
            if ax::is_trusted() {
                eprintln!("{PERMISSION_PRESENT}");
            } else {
                ax::prompt_for_trust();
                eprintln!("{PERMISSION_HELP}");
            }
            listen(target, config, faceless)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let command = match parse_args(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("jari: {message}\n\n{}", usage());
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_without_permission_leaves_the_window_alone() {
        let line = press(false, "MoveToLeftHalf", || panic!("window touched"));
        assert_eq!(line, "MoveToLeftHalf 실패: 손쉬운 사용 권한 없음");
    }

    #[test]
    fn press_with_permission_moves_the_window() {
        let moved = Rect {
            x: 0.0,
            y: 0.0,
            w: 855.0,
            h: 1074.0,
        };
        let line = press(true, "MoveToLeftHalf", || Ok(Outcome::Moved(moved)));
        assert_eq!(line, "MoveToLeftHalf 0 0 855 1074");
    }
}
