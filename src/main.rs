use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{env, io};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use salpi::app::{self, App, Effect, Key};
use salpi::collect::{Cadence, Sampler, Snapshot};
use salpi::control;
use salpi::history::History;
use salpi::ui;

const DEFAULT_INTERVAL_MS: u64 = 1000;
const MIN_INTERVAL_MS: u64 = 250;
const CADENCE: Cadence = Cadence {
    process_list_every: 2,
    volume_list_every: 10,
};

const USAGE: &str = "salpi — 맥북 리소스 모니터

사용법: salpi [--interval <ms>]

  --interval <ms>  요약 갱신 주기(밀리초, 기본 1000, 최소 250)
  --help           이 도움말
  --version        버전

화면에서 ? 를 누르면 키 안내가 나옵니다.
다른 사용자의 프로세스까지 보고 제어하려면 sudo salpi 로 실행합니다.";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Run(Duration),
    Help,
    Version,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut interval = DEFAULT_INTERVAL_MS;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--version" | "-V" => return Ok(Command::Version),
            "--interval" => {
                let value = args
                    .next()
                    .ok_or("--interval 뒤에 밀리초 값이 필요합니다")?;
                interval = value
                    .parse()
                    .map_err(|_| format!("--interval 값이 올바르지 않습니다: {value}"))?;
            }
            other => return Err(format!("알 수 없는 인자입니다: {other}")),
        }
    }
    Ok(Command::Run(Duration::from_millis(
        interval.max(MIN_INTERVAL_MS),
    )))
}

fn to_key(event: KeyEvent) -> Option<Key> {
    if event.modifiers.contains(KeyModifiers::CONTROL) {
        return (event.code == KeyCode::Char('c')).then_some(Key::CtrlC);
    }
    Some(match event.code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Backspace => Key::Backspace,
        _ => return None,
    })
}

fn warm_up(sampler: &mut Sampler) -> Snapshot {
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);
    snap
}

fn run(terminal: &mut DefaultTerminal, mut sampler: Sampler, interval: Duration) -> io::Result<()> {
    let mut snap = warm_up(&mut sampler);
    let mut hist = History::default();
    let mut app = App::new(std::process::id());
    let mut next_sample = Instant::now() + interval;

    loop {
        let size = terminal.size()?;
        app.page = ui::table_rows(size.width, size.height);
        app.sync(&snap);
        terminal.draw(|frame| ui::draw(frame, &app, &snap, &hist))?;

        if event::poll(next_sample.saturating_duration_since(Instant::now()))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && let Some(key) = to_key(key)
        {
            match app::update(&mut app, key, &snap) {
                Some(Effect::Quit) => return Ok(()),
                Some(Effect::Apply(req)) => {
                    let result = control::apply(&req);
                    app.on_applied(&req, result);
                }
                None => {}
            }
        }

        if Instant::now() >= next_sample {
            sampler.sample(&mut snap);
            hist.record(&snap);
            next_sample = Instant::now() + interval;
        }
    }
}

fn main() -> ExitCode {
    let interval = match parse_args(env::args().skip(1)) {
        Ok(Command::Run(interval)) => interval,
        Ok(Command::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            println!("salpi {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("salpi: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let sampler = match Sampler::new(CADENCE) {
        Ok(sampler) => sampler,
        Err(e) => {
            eprintln!("salpi: 시스템 정보를 읽을 수 없습니다: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, sampler, interval);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("salpi: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn interval_defaults_to_one_second() {
        assert_eq!(parse(&[]), Ok(Command::Run(Duration::from_millis(1000))));
    }

    #[test]
    fn interval_is_read_and_floored_at_250() {
        assert_eq!(
            parse(&["--interval", "500"]),
            Ok(Command::Run(Duration::from_millis(500)))
        );
        assert_eq!(
            parse(&["--interval", "100"]),
            Ok(Command::Run(Duration::from_millis(250)))
        );
    }

    #[test]
    fn help_and_version() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["--version"]), Ok(Command::Version));
    }

    #[test]
    fn bad_arguments_are_errors() {
        assert!(parse(&["--interval"]).is_err());
        assert!(parse(&["--interval", "fast"]).is_err());
        assert!(parse(&["--bogus"]).is_err());
    }

    #[test]
    fn ctrl_c_and_plain_keys_translate() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(to_key(ctrl_c), Some(Key::CtrlC));
        let ctrl_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL);
        assert_eq!(to_key(ctrl_x), None);
        let shift_k = KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT);
        assert_eq!(to_key(shift_k), Some(Key::Char('K')));
        assert_eq!(
            to_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
            Some(Key::Up)
        );
        assert_eq!(
            to_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE)),
            None
        );
    }
}
