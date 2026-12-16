use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};
use std::{io, mem, ptr};

use sysinfo::{DiskRefreshKind, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::readings::{Battery, CpuSplit, Link, MemSplit};

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub cpu: Cpu,
    pub mem: Mem,
    pub disks: Vec<Disk>,
    pub disk_io: IoRate,
    pub net: NetRate,
    pub procs: Vec<Proc>,
    /// Filled by `readings::Readings`, which only the menu bar form runs.
    pub cpu_split: Option<CpuSplit>,
    pub mem_split: Option<MemSplit>,
    /// `None` means no battery is installed.
    pub battery: Option<Battery>,
    /// `None` means there is no default route.
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub total: f32,
    pub cores: Vec<f32>,
    pub load: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Mem {
    pub total: u64,
    pub used: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub pressure: Pressure,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pressure {
    Normal,
    Warn,
    Critical,
    #[default]
    Unknown,
}

impl Pressure {
    /// `kern.memorystatus_vm_pressure_level` reports 1, 2 or 4.
    pub fn from_level(level: i32) -> Self {
        match level {
            1 => Self::Normal,
            2 => Self::Warn,
            4 => Self::Critical,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "정상",
            Self::Warn => "주의",
            Self::Critical => "위험",
            Self::Unknown => "알 수 없음",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

impl Disk {
    pub fn name(&self) -> &str {
        self.mount.strip_prefix("/Volumes/").unwrap_or(&self.mount)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IoRate {
    pub read: u64,
    pub write: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetRate {
    pub rx: u64,
    pub tx: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub readable: Option<ProcDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcDetail {
    pub parent: Option<u32>,
    pub user: String,
    /// Percent of one core, so it can exceed 100.
    pub cpu: f32,
    pub mem: u64,
    pub state: RunState,
    pub start_time: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Idle,
    Run,
    Sleep,
    Stop,
    Zombie,
    Unknown,
}

impl RunState {
    pub fn from_kernel(status: u32) -> Self {
        match status {
            libc::SIDL => Self::Idle,
            libc::SRUN => Self::Run,
            libc::SSLEEP => Self::Sleep,
            libc::SSTOP => Self::Stop,
            libc::SZOMB => Self::Zombie,
            _ => Self::Unknown,
        }
    }
}

pub fn is_shown_disk(mount: &str) -> bool {
    mount == "/" || mount.starts_with("/Volumes/")
}

pub fn is_counted_interface(name: &str) -> bool {
    name.starts_with("en")
}

pub fn per_second(bytes: u64, elapsed: Duration) -> u64 {
    let secs = elapsed.as_secs_f64();
    if secs <= 0.0 {
        return 0;
    }
    (bytes as f64 / secs).round() as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cadence {
    pub process_list_every: u32,
    pub volume_list_every: u32,
}

pub struct Sampler {
    sys: System,
    disks: Disks,
    nets: Networks,
    users: HashMap<u32, String>,
    last: Instant,
    tick: u64,
    cadence: Cadence,
}

impl Sampler {
    pub fn new(cadence: Cadence) -> io::Result<Self> {
        let err = |e: sysinfo::Error| io::Error::other(e.to_string());
        Ok(Self {
            sys: System::new().map_err(err)?,
            disks: Disks::new_with_refreshed_list().map_err(err)?,
            nets: Networks::new_with_refreshed_list().map_err(err)?,
            users: HashMap::new(),
            last: Instant::now(),
            tick: 0,
            cadence,
        })
    }

    pub fn sample_cpu_mem(&mut self, snap: &mut Snapshot) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let load = System::load_average().map_or([0.0; 3], |l| [l.one, l.five, l.fifteen]);
        snap.cpu = Cpu {
            total: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().iter().map(|c| c.usage()).collect(),
            load,
        };
        snap.mem = Mem {
            total: self.sys.total_memory(),
            used: self.sys.used_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            pressure: memory_pressure(),
        };
    }

    pub fn sample(&mut self, snap: &mut Snapshot) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last);
        self.last = now;

        self.sample_cpu_mem(snap);
        // Listing volumes costs about 40 ms (a CoreFoundation property query per
        // mount) and space changes slowly. The IOKit byte counters are cheap.
        if self
            .tick
            .is_multiple_of(self.cadence.volume_list_every.into())
        {
            self.disks.refresh(true);
        } else {
            for d in &mut self.disks {
                if is_shown_disk(&d.mount_point().to_string_lossy()) {
                    d.refresh_specifics(DiskRefreshKind::nothing().with_io_usage());
                }
            }
        }
        self.nets.refresh(true);

        snap.disks.clear();
        let (mut read, mut write) = (0, 0);
        for d in self.disks.iter() {
            let mount = d.mount_point().to_string_lossy();
            if !is_shown_disk(&mount) {
                continue;
            }
            let io = d.usage();
            read += io.read_bytes;
            write += io.written_bytes;
            snap.disks.push(Disk {
                mount: mount.into_owned(),
                total: d.total_space(),
                available: d.available_space(),
            });
        }
        snap.disks
            .sort_by(|a, b| (a.mount != "/", &a.mount).cmp(&(b.mount != "/", &b.mount)));
        snap.disk_io = IoRate {
            read: per_second(read, elapsed),
            write: per_second(write, elapsed),
        };

        let (mut rx, mut tx) = (0, 0);
        for (name, data) in self.nets.iter() {
            if is_counted_interface(&name.to_string_lossy()) {
                rx += data.received();
                tx += data.transmitted();
            }
        }
        snap.net = NetRate {
            rx: per_second(rx, elapsed),
            tx: per_second(tx, elapsed),
        };

        if self
            .tick
            .is_multiple_of(self.cadence.process_list_every.into())
        {
            self.refresh_processes(snap);
        }
        self.tick += 1;
    }

    pub fn refresh_processes(&mut self, snap: &mut Snapshot) {
        let kind = ProcessRefreshKind::nothing().with_cpu();
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

        let users = &mut self.users;
        snap.procs.clear();
        snap.procs.extend(self.sys.processes().values().map(|p| {
            let pid = p.pid().as_u32();
            // sysinfo leaves the uid unset exactly when the kernel refused the
            // process info, which is the "name only" case.
            let readable = p.user_id().map(|uid| ProcDetail {
                parent: p.parent().map(|pp| pp.as_u32()),
                user: user_name(users, **uid),
                cpu: p.cpu_usage(),
                mem: phys_footprint(pid).unwrap_or(0),
                state: kernel_info(pid)
                    .map_or(RunState::Unknown, |k| RunState::from_kernel(k.status)),
                start_time: p.start_time(),
            });
            Proc {
                pid,
                name: p.name().to_string_lossy().into_owned(),
                readable,
            }
        }));
    }
}

pub(crate) struct KernelInfo {
    pub status: u32,
    pub start_time: u64,
}

pub(crate) fn kernel_info(pid: u32) -> io::Result<KernelInfo> {
    let no_such_process = || io::Error::from_raw_os_error(libc::ESRCH);
    let pid = i32::try_from(pid).map_err(|_| no_such_process())?;
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let n = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            &mut info as *mut _ as *mut c_void,
            size,
        )
    };
    if n == size {
        Ok(KernelInfo {
            status: info.pbi_status,
            start_time: info.pbi_start_tvsec,
        })
    } else {
        let err = io::Error::last_os_error();
        Err(match err.raw_os_error() {
            Some(0) | None => no_such_process(),
            Some(_) => err,
        })
    }
}

fn phys_footprint(pid: u32) -> Option<u64> {
    let pid = i32::try_from(pid).ok()?;
    let mut info: libc::rusage_info_v0 = unsafe { mem::zeroed() };
    // SAFETY: flavor V0 makes the kernel write one `rusage_info_v0` into `info`.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V0,
            &mut info as *mut _ as *mut libc::rusage_info_t,
        )
    };
    (rc == 0).then_some(info.ri_phys_footprint)
}

fn memory_pressure() -> Pressure {
    let mut level: libc::c_int = 0;
    let mut size = mem::size_of::<libc::c_int>();
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.memorystatus_vm_pressure_level".as_ptr(),
            &mut level as *mut _ as *mut c_void,
            &mut size,
            ptr::null_mut(),
            0,
        )
    };
    if rc == 0 {
        Pressure::from_level(level)
    } else {
        Pressure::Unknown
    }
}

fn user_name(cache: &mut HashMap<u32, String>, uid: u32) -> String {
    cache
        .entry(uid)
        .or_insert_with(|| lookup_user(uid).unwrap_or_else(|| uid.to_string()))
        .clone()
}

fn lookup_user(uid: u32) -> Option<String> {
    let mut pwd: libc::passwd = unsafe { mem::zeroed() };
    let mut buf = [0 as libc::c_char; 4096];
    let mut found = ptr::null_mut();
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut found) };
    if rc != 0 || found.is_null() {
        return None;
    }
    // SAFETY: on success `pw_name` points to a NUL-terminated string inside `buf`.
    Some(
        unsafe { CStr::from_ptr(pwd.pw_name) }
            .to_string_lossy()
            .into_owned(),
    )
}
