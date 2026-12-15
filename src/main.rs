use jari::action::{self, Action, ActionSpec};
use jari::ax::{self, AxError, Target};
use jari::geometry::{self, Rect};
use jari::screens;
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use std::fmt;
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  jari run [--pid <PID>] [--config <path>]   단축키 대기
  jari do <action>... [--pid <PID>]          동작 실행 후 종료
  jari frame [--pid <PID>]                   대상 창 위치 · 크기(Cocoa 좌표)
  jari screens                               디스플레이별 영역(Cocoa 좌표)
  jari check                                 손쉬운 사용 권한 상태

--pid: 맨 앞 창 대신 그 프로세스의 창을 대상으로 함
--config: 기본 설정 파일 대신 그 파일의 단축키 사용

actions:";

const PERMISSION_HELP: &str = "손쉬운 사용 권한 없음: 시스템 설정 > 개인정보 보호 및 보안 > 손쉬운 사용에서 jari(또는 jari 를 실행한 터미널) 허용 필요";

const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

enum Command {
    Check,
    Screens,
    Frame(Target),
    Do {
        actions: Vec<&'static ActionSpec>,
        target: Target,
    },
    Help,
    Version,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let Some(name) = args.next() else {
        return Ok(Command::Help);
    };
    let mut target = Target::Frontmost;
    let mut positional = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pid" => {
                let pid = args.next().ok_or("--pid 뒤에 PID 필요")?;
                let pid = pid.parse().map_err(|_| format!("PID 아님: {pid}"))?;
                target = Target::Process(pid);
            }
            _ if arg.starts_with('-') => return Err(format!("알 수 없는 옵션 {arg}")),
            _ => positional.push(arg),
        }
    }
    let takes_target = matches!(name.as_str(), "frame" | "do");
    if !takes_target && target != Target::Frontmost {
        return Err(format!("{name} 은 --pid 를 받지 않음"));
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
    Ax(AxError),
    FullScreen,
    NoDisplays,
    OneDisplay,
}

impl From<AxError> for MoveError {
    fn from(e: AxError) -> MoveError {
        MoveError::Ax(e)
    }
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MoveError::Ax(e) => e.fmt(f),
            MoveError::FullScreen => write!(f, "전체 화면 모드 창은 옮기지 않음"),
            MoveError::NoDisplays => write!(f, "디스플레이 없음"),
            MoveError::OneDisplay => write!(f, "옮겨 갈 다른 디스플레이 없음"),
        }
    }
}

enum Outcome {
    Moved,
    AlreadyThere,
}

/// Performs actions on the target window.
struct Mover {
    mtm: MainThreadMarker,
    target: Target,
}

impl Mover {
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
        let (goal, dest) = match action {
            Action::Place(placement) => (
                geometry::place(placement, current, displays[source].visible),
                source,
            ),
            Action::MoveToDisplay(direction) => {
                let dest = geometry::neighbor(source, displays.len(), direction)
                    .ok_or(MoveError::OneDisplay)?;
                (
                    geometry::move_to_display(current, displays[dest].visible),
                    dest,
                )
            }
            Action::History(_) => unimplemented!("history arrives with the history module"),
        };
        if goal == current {
            return Ok(Outcome::AlreadyThere);
        }
        window.set_frame(screens::to_ax(goal, primary_height))?;
        let moved = screens::to_cocoa(window.frame()?, primary_height);
        if moved == goal {
            return Ok(Outcome::Moved);
        }
        let inside = geometry::shift_inside(moved, displays[dest].visible);
        if inside != moved {
            let at = screens::to_ax(inside, primary_height);
            window.set_position(at.x, at.y)?;
        }
        Ok(Outcome::Moved)
    }
}

fn without_negative_zero(v: f64) -> f64 {
    v + 0.0
}

fn show(r: Rect) -> String {
    let n = without_negative_zero;
    format!("{} {} {} {}", n(r.x), n(r.y), n(r.w), n(r.h))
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

fn run(command: Command) -> Result<(), ExitCode> {
    match command {
        Command::Help => println!("{}", usage()),
        Command::Version => println!("jari {}", env!("CARGO_PKG_VERSION")),
        Command::Check => {
            require_permission()?;
            println!("손쉬운 사용 권한 있음");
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
            let frame = ax::window(target).and_then(|w| w.frame()).map_err(|e| {
                eprintln!("jari: {e}");
                ExitCode::from(EXIT_FAILURE)
            })?;
            println!("{}", show(screens::to_cocoa(frame, primary_height)));
        }
        Command::Do { actions, target } => {
            require_permission()?;
            let mut mover = Mover {
                mtm: main_thread(),
                target,
            };
            for spec in actions {
                if let Err(e) = mover.perform(spec.action) {
                    eprintln!("jari: {}: {e}", spec.cli_name);
                    return Err(ExitCode::from(EXIT_FAILURE));
                }
            }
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
