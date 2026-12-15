mod appkit;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use objc2::MainThreadMarker;
use salpi::collect::Sampler;

const USAGE: &str = "salpi-bar — 맥북 리소스 모니터(메뉴바)

사용법: salpi-bar

  --help     이 도움말
  --version  버전

메뉴바에 CPU · 메모리 사용률을 표시하고, 누르면 요약과 프로세스 제어 메뉴를 엽니다.";

fn detail_path(bar_exe: &Path) -> PathBuf {
    bar_exe.with_file_name("salpi")
}

fn detail_command(salpi: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg(salpi);
    command
}

fn main() -> ExitCode {
    if let Some(arg) = std::env::args().nth(1) {
        return match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                ExitCode::SUCCESS
            }
            "--version" | "-V" => {
                println!("salpi-bar {}", env!("CARGO_PKG_VERSION"));
                ExitCode::SUCCESS
            }
            other => {
                eprintln!("salpi-bar: 알 수 없는 인자입니다: {other}\n\n{USAGE}");
                ExitCode::from(2)
            }
        };
    }
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let sampler = match Sampler::new(appkit::CADENCE) {
        Ok(sampler) => sampler,
        Err(e) => {
            eprintln!("salpi-bar: 시스템 정보를 읽을 수 없습니다: {e}");
            return ExitCode::FAILURE;
        }
    };
    let detail = std::env::current_exe().ok().map(|exe| detail_path(&exe));
    appkit::run(mtm, sampler, detail);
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
}
