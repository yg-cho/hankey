use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use salpi::app::{Action, Request, Target};
use salpi::collect::{Cadence, RunState, Sampler, Snapshot};
use salpi::control::{ControlError, apply, check_pid};

const TERMINAL: Cadence = Cadence {
    process_list_every: 2,
    volume_list_every: 10,
};

struct SleepChild(Child);

impl SleepChild {
    fn spawn() -> Self {
        Self(
            Command::new("sleep")
                .arg("300")
                .spawn()
                .expect("spawn sleep"),
        )
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn is_alive(&mut self) -> bool {
        self.0.try_wait().expect("try_wait").is_none()
    }
}

impl Drop for SleepChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn target_of(sampler: &mut Sampler, snap: &mut Snapshot, pid: u32) -> Target {
    sampler.refresh_processes(snap);
    let proc = snap
        .procs
        .iter()
        .find(|p| p.pid == pid)
        .expect("child in snapshot");
    let detail = proc.readable.as_ref().expect("own child is readable");
    Target {
        pid,
        start_time: detail.start_time,
        name: proc.name.clone(),
    }
}

fn wait_for_state(sampler: &mut Sampler, snap: &mut Snapshot, pid: u32, want: RunState) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        sampler.refresh_processes(snap);
        let state = snap
            .procs
            .iter()
            .find(|p| p.pid == pid)
            .and_then(|p| p.readable.as_ref())
            .map(|d| d.state);
        if state == Some(want) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "pid {pid} state {state:?}, wanted {want:?}"
        );
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn suspend_resume_then_terminate_a_child() {
    let mut child = SleepChild::spawn();
    let pid = child.pid();
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    let target = target_of(&mut sampler, &mut snap, pid);
    assert_eq!(target.name, "sleep");
    wait_for_state(&mut sampler, &mut snap, pid, RunState::Run);

    let send = |action| {
        apply(&Request {
            target: target.clone(),
            action,
        })
    };

    assert_eq!(send(Action::Suspend), Ok(()));
    wait_for_state(&mut sampler, &mut snap, pid, RunState::Stop);

    assert_eq!(send(Action::Resume), Ok(()));
    wait_for_state(&mut sampler, &mut snap, pid, RunState::Run);

    assert_eq!(send(Action::Terminate), Ok(()));
    let status = child.0.wait().expect("wait");
    assert_eq!(status.signal(), Some(libc::SIGTERM));
}

#[test]
fn request_with_other_start_time_is_refused_and_child_lives() {
    let mut child = SleepChild::spawn();
    let pid = child.pid();
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    let mut target = target_of(&mut sampler, &mut snap, pid);
    target.start_time -= 1;

    let result = apply(&Request {
        target,
        action: Action::Terminate,
    });

    assert_eq!(result, Err(ControlError::Changed));
    sleep(Duration::from_millis(100));
    assert!(child.is_alive());
}

#[test]
fn kill_ends_a_child_with_sigkill() {
    let mut child = SleepChild::spawn();
    let pid = child.pid();
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    let target = target_of(&mut sampler, &mut snap, pid);

    assert_eq!(
        apply(&Request {
            target,
            action: Action::Kill
        }),
        Ok(())
    );
    let status = child.0.wait().expect("wait");
    assert_eq!(status.signal(), Some(libc::SIGKILL));
}

#[test]
fn pid_zero_one_and_self_are_protected() {
    assert_eq!(check_pid(0, 4242), Err(ControlError::Protected));
    assert_eq!(check_pid(1, 4242), Err(ControlError::Protected));
    assert_eq!(check_pid(4242, 4242), Err(ControlError::Myself));
    assert_eq!(check_pid(4243, 4242), Ok(()));
}

#[test]
fn spec_failure_messages() {
    assert_eq!(ControlError::Changed.to_string(), "프로세스가 바뀌었습니다");
    assert_eq!(
        ControlError::PermissionDenied.to_string(),
        "권한이 없습니다. sudo 로 실행하면 가능합니다"
    );
    assert_eq!(ControlError::Gone.to_string(), "이미 종료된 프로세스입니다");
}
