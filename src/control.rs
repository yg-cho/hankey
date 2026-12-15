//! Signal boundary: the last checks before `kill(2)`, then the call itself.

use std::{fmt, io};

use crate::app::Request;
use crate::collect::kernel_info;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    /// PID 0 or 1.
    Protected,
    /// salpi itself.
    Myself,
    /// Owned by another user, so there is no start time to check against.
    Unreadable,
    /// Suspending salpi's own terminal or shell would leave no way to resume it.
    Ancestor,
    /// The pid now names a different process.
    Changed,
    PermissionDenied,
    Gone,
    Os(i32),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protected => f.write_str("PID 0 · 1 은 제어할 수 없습니다"),
            Self::Myself => f.write_str("salpi 자신은 제어할 수 없습니다"),
            Self::Unreadable => f.write_str("조회할 수 없는 프로세스입니다. sudo 로 실행하면 가능합니다"),
            Self::Ancestor => f.write_str("salpi 를 실행한 터미널 · 셸은 일시 정지할 수 없습니다"),
            Self::Changed => f.write_str("프로세스가 바뀌었습니다"),
            Self::PermissionDenied => f.write_str("권한이 없습니다. sudo 로 실행하면 가능합니다"),
            Self::Gone => f.write_str("이미 종료된 프로세스입니다"),
            Self::Os(code) => write!(f, "신호를 보내지 못했습니다(오류 {code})"),
        }
    }
}

/// PID 0, PID 1 and salpi itself are never signalled.
pub fn check_pid(pid: u32, self_pid: u32) -> Result<(), ControlError> {
    if pid <= 1 {
        Err(ControlError::Protected)
    } else if pid == self_pid {
        Err(ControlError::Myself)
    } else {
        Ok(())
    }
}

/// Sends the request's signal if the pid still names the process the user chose.
pub fn apply(req: &Request) -> Result<(), ControlError> {
    let pid = req.target.pid;
    check_pid(pid, std::process::id())?;
    // kill(2) reads 0 and negative pids as process groups; check_pid and this
    // conversion keep both out.
    let raw = i32::try_from(pid).map_err(|_| ControlError::Gone)?;
    let current = kernel_info(pid).map_err(from_errno)?;
    if current.start_time != req.target.start_time {
        return Err(ControlError::Changed);
    }
    // SAFETY: kill(2) has no memory-safety preconditions.
    if unsafe { libc::kill(raw, req.action.spec().signal) } == 0 {
        Ok(())
    } else {
        Err(from_errno(io::Error::last_os_error().raw_os_error().unwrap_or(0)))
    }
}

fn from_errno(code: i32) -> ControlError {
    match code {
        libc::EPERM => ControlError::PermissionDenied,
        libc::ESRCH => ControlError::Gone,
        n => ControlError::Os(n),
    }
}
