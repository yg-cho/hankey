mod appkit;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use objc2::MainThreadMarker;
use salpi::bar::TitleStyle;
use salpi::collect::Sampler;

const USAGE: &str = "salpi-bar — 맥북 리소스 모니터(메뉴바)

사용법: salpi-bar [--style <bars|numbers|text>]

  --style    메뉴바 표시 형식(막대 · 숫자 · 글자). 이 실행에만 적용, 저장된 선택은 읽지도 바꾸지도 않음
  --help     이 도움말
  --version  버전

메뉴바에 CPU · 메모리 사용률을 표시하고, 누르면 요약과 프로세스 제어 메뉴를 엽니다.
형식은 메뉴의 `메뉴바 표시` 에서 고르며, 고른 형식은 다음 실행에도 유지됩니다.";

fn detail_path(bar_exe: &Path) -> PathBuf {
    bar_exe.with_file_name("salpi")
}

fn detail_command(salpi: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg(salpi);
    command
}

enum Cli {
    Help,
    Version,
    Run(Option<TitleStyle>),
}

fn parse(args: &[&str]) -> Result<Cli, String> {
    match args {
        [] => Ok(Cli::Run(None)),
        ["--help" | "-h"] => Ok(Cli::Help),
        ["--version" | "-V"] => Ok(Cli::Version),
        ["--style", key] => TitleStyle::from_key(key)
            .map(|style| Cli::Run(Some(style)))
            .ok_or_else(|| format!("알 수 없는 형식입니다: {key}")),
        ["--style"] => Err("--style 다음에 형식이 필요합니다".to_string()),
        [other, ..] => Err(format!("알 수 없는 인자입니다: {other}")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let fixed_style = match parse(&args) {
        Ok(Cli::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Cli::Version) => {
            println!("salpi-bar {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Cli::Run(style)) => style,
        Err(e) => {
            eprintln!("salpi-bar: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let sampler = match Sampler::new(appkit::CADENCE) {
        Ok(sampler) => sampler,
        Err(e) => {
            eprintln!("salpi-bar: 시스템 정보를 읽을 수 없습니다: {e}");
            return ExitCode::FAILURE;
        }
    };
    let detail = std::env::current_exe().ok().map(|exe| detail_path(&exe));
    appkit::run(mtm, sampler, detail, fixed_style);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_opens_the_sibling_salpi_with_open() {
        let command = detail_command(&detail_path(Path::new("/opt/tools/salpi-bar")));
        assert_eq!(command.get_program(), "open");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["/opt/tools/salpi"]);
    }

    #[test]
    fn style_flag_fixes_the_style_for_this_run_only() {
        assert!(matches!(parse(&[]), Ok(Cli::Run(None))));
        for (key, style) in [
            ("bars", TitleStyle::Bars),
            ("numbers", TitleStyle::Numbers),
            ("text", TitleStyle::Text),
        ] {
            assert!(matches!(parse(&["--style", key]), Ok(Cli::Run(Some(s))) if s == style));
        }
        assert!(parse(&["--style"]).is_err());
        assert!(parse(&["--style", "dots"]).is_err());
        assert!(parse(&["--style", "bars", "x"]).is_err());
        assert!(parse(&["--bogus"]).is_err());
    }
}
