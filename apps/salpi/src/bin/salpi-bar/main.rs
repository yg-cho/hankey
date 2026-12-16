mod appkit;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use objc2::MainThreadMarker;
use salpi::bar::TitleStyle;
use salpi::collect::Sampler;

const USAGE: &str = "salpi-bar — 맥북 리소스 모니터(메뉴바)

사용법: salpi-bar [--style <bars|numbers|text>]
       salpi-bar --render <png 경로> [--appearance <light|dark>]

  --style       메뉴바 표시 형식(막대 · 숫자 · 글자). 이 실행에만 적용, 저장된 선택은 읽지도 바꾸지도 않음
  --render      요약 패널을 현재 값으로 그려 PNG(2배 해상도)로 저장하고 종료. 메뉴바 항목 · 저장된 선택 사용 안 함
  --appearance  --render 의 밝은 · 어두운 모양. 없으면 시스템 설정
  --help        이 도움말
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
    Render { path: PathBuf, dark: Option<bool> },
}

fn appearance(key: &str) -> Result<bool, String> {
    match key {
        "dark" => Ok(true),
        "light" => Ok(false),
        _ => Err(format!("알 수 없는 모양입니다: {key}")),
    }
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
        ["--render", path] => Ok(Cli::Render {
            path: PathBuf::from(path),
            dark: None,
        }),
        ["--render", path, "--appearance", key] => Ok(Cli::Render {
            path: PathBuf::from(path),
            dark: Some(appearance(key)?),
        }),
        ["--render", ..] => Err("--render <png 경로> [--appearance <light|dark>]".to_string()),
        [other, ..] => Err(format!("알 수 없는 인자입니다: {other}")),
    }
}

fn sampler() -> Result<Sampler, ExitCode> {
    Sampler::new(appkit::CADENCE).map_err(|e| {
        eprintln!("salpi-bar: 시스템 정보를 읽을 수 없습니다: {e}");
        ExitCode::FAILURE
    })
}

fn render(path: &Path, dark: Option<bool>) -> ExitCode {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let sampler = match sampler() {
        Ok(sampler) => sampler,
        Err(code) => return code,
    };
    match appkit::render(mtm, sampler, path, dark) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("salpi-bar: {e}");
            ExitCode::FAILURE
        }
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
        Ok(Cli::Render { path, dark }) => return render(&path, dark),
        Err(e) => {
            eprintln!("salpi-bar: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let sampler = match sampler() {
        Ok(sampler) => sampler,
        Err(code) => return code,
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

    #[test]
    fn render_flag_takes_a_path_and_an_optional_appearance() {
        let render = |args: &[&str]| match parse(args) {
            Ok(Cli::Render { path, dark }) => Some((path, dark)),
            _ => None,
        };
        let png = PathBuf::from("/tmp/p.png");
        assert_eq!(
            render(&["--render", "/tmp/p.png"]),
            Some((png.clone(), None))
        );
        assert_eq!(
            render(&["--render", "/tmp/p.png", "--appearance", "dark"]),
            Some((png.clone(), Some(true)))
        );
        assert_eq!(
            render(&["--render", "/tmp/p.png", "--appearance", "light"]),
            Some((png, Some(false)))
        );
        assert!(parse(&["--render"]).is_err());
        assert!(parse(&["--render", "/tmp/p.png", "--appearance", "dim"]).is_err());
        assert!(parse(&["--render", "/tmp/p.png", "--style", "bars"]).is_err());
    }
}
