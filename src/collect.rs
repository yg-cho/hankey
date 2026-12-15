//! System boundary. `Sampler` owns the sysinfo handles and the previous counters,
//! and writes plain `Snapshot` data that the rest of the program reads.

use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};
use std::{io, mem, ptr};

use sysinfo::{DiskRefreshKind, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub cpu: Cpu,
    pub mem: Mem,
    pub disks: Vec<Disk>,
    pub disk_io: IoRate,
    pub net: NetRate,
    pub procs: Vec<Proc>,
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

/// Bytes per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IoRate {
    pub read: u64,
    pub write: u64,
}

/// Bytes per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetRate {
    pub rx: u64,
    pub tx: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    /// `None`: owned by another user, so only the name is readable.
    pub detail: Option<ProcDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcDetail {
    pub parent: Option<u32>,
    pub user: String,
    /// Percent of one core, so it can exceed 100.
    pub cpu: f32,
    /// Physical footprint in bytes.
    pub mem: u64,
    pub state: RunState,
    /// Seconds since the epoch, as the kernel records it.
    pub start_time: u64,
}

/// Kernel process status (`p_stat`).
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

/// `/` and external `/Volumes/*`. `/System/Volumes/*` repeats the `/` container.
pub fn is_shown_disk(mount: &str) -> bool {
    mount == "/" || mount.starts_with("/Volumes/")
}

/// `en*` only. `lo*`, `utun*` and the rest carry traffic already counted on `en*`.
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

pub struct Sampler {
    sys: System,
    disks: Disks,
    nets: Networks,
    users: HashMap<u32, String>,
    last: Instant,
    tick: u64,
}

impl Sampler {
    pub fn new() -> io::Result<Self> {
        let err = |e: sysinfo::Error| io::Error::other(e.to_string());
        Ok(Self {
            sys: System::new().map_err(err)?,
            disks: Disks::new_with_refreshed_list().map_err(err)?,
            nets: Networks::new_with_refreshed_list().map_err(err)?,
            users: HashMap::new(),
            last: Instant::now(),
            tick: 0,
        })
    }

    /// Summary values and disk byte counters on every call, the process list on
    /// every second call, the volume list and space on every tenth.
    pub fn sample(&mut self, snap: &mut Snapshot) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last);
        self.last = now;

        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        // Listing volumes costs about 40 ms (a CoreFoundation property query per
        // mount) and space changes slowly. The IOKit byte counters are cheap.
        if self.tick.is_multiple_of(10) {
            self.disks.refresh(true);
        } else {
            for d in &mut self.disks {
                if is_shown_disk(&d.mount_point().to_string_lossy()) {
                    d.refresh_specifics(DiskRefreshKind::nothing().with_io_usage());
                }
            }
        }
        self.nets.refresh(true);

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
        snap.disks.sort_by(|a, b| (a.mount != "/", &a.mount).cmp(&(b.mount != "/", &b.mount)));
        snap.disk_io = IoRate { read: per_second(read, elapsed), write: per_second(write, elapsed) };

        let (mut rx, mut tx) = (0, 0);
        for (name, data) in self.nets.iter() {
            if is_counted_interface(&name.to_string_lossy()) {
                rx += data.received();
                tx += data.transmitted();
            }
        }
        snap.net = NetRate { rx: per_second(rx, elapsed), tx: per_second(tx, elapsed) };

        if self.tick.is_multiple_of(2) {
            self.refresh_processes(snap);
        }
        self.tick += 1;
    }

    /// Re-reads the process list now, outside the regular cadence.
    pub fn refresh_processes(&mut self, snap: &mut Snapshot) {
        let kind = ProcessRefreshKind::nothing().with_cpu();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

        let users = &mut self.users;
        snap.procs.clear();
        snap.procs.extend(self.sys.processes().values().map(|p| {
            let pid = p.pid().as_u32();
            // sysinfo leaves the uid unset exactly when the kernel refused the
            // process info, which is the "name only" case.
            let detail = p.user_id().map(|uid| ProcDetail {
                parent: p.parent().map(|pp| pp.as_u32()),
                user: user_name(users, **uid),
                cpu: p.cpu_usage(),
                mem: phys_footprint(pid).unwrap_or(0),
                state: kernel_info(pid).map_or(RunState::Unknown, |k| RunState::from_kernel(k.status)),
                start_time: p.start_time(),
            });
            Proc { pid, name: p.name().to_string_lossy().into_owned(), detail }
        }));
    }
}

pub(crate) struct KernelInfo {
    pub status: u32,
    pub start_time: u64,
}

/// Reads one process's kernel record. `Err` holds the errno.
pub(crate) fn kernel_info(pid: u32) -> Result<KernelInfo, i32> {
    let pid = i32::try_from(pid).map_err(|_| libc::ESRCH)?;
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: `info` is a writable buffer of exactly `size` bytes.
    let n = unsafe {
        libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut c_void, size)
    };
    if n == size {
        Ok(KernelInfo { status: info.pbi_status, start_time: info.pbi_start_tvsec })
    } else {
        Err(io::Error::last_os_error().raw_os_error().filter(|&e| e != 0).unwrap_or(libc::ESRCH))
    }
}

/// The kernel's physical footprint, the memory figure Activity Monitor and `top` show.
fn phys_footprint(pid: u32) -> Option<u64> {
    let pid = i32::try_from(pid).ok()?;
    let mut info: libc::rusage_info_v0 = unsafe { mem::zeroed() };
    // SAFETY: flavor V0 makes the kernel write one `rusage_info_v0` into `info`.
    let rc = unsafe {
        libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V0, &mut info as *mut _ as *mut libc::rusage_info_t)
    };
    (rc == 0).then_some(info.ri_phys_footprint)
}

fn memory_pressure() -> Pressure {
    let mut level: libc::c_int = 0;
    let mut size = mem::size_of::<libc::c_int>();
    // SAFETY: `level` is a writable c_int and `size` holds its length.
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.memorystatus_vm_pressure_level".as_ptr(),
            &mut level as *mut _ as *mut c_void,
            &mut size,
            ptr::null_mut(),
            0,
        )
    };
    if rc == 0 { Pressure::from_level(level) } else { Pressure::Unknown }
}

fn user_name(cache: &mut HashMap<u32, String>, uid: u32) -> String {
    cache.entry(uid).or_insert_with(|| lookup_user(uid).unwrap_or_else(|| uid.to_string())).clone()
}

fn lookup_user(uid: u32) -> Option<String> {
    let mut pwd: libc::passwd = unsafe { mem::zeroed() };
    let mut buf = [0 as libc::c_char; 4096];
    let mut found = ptr::null_mut();
    // SAFETY: every pointer refers to a live local of the advertised size.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut found) };
    if rc != 0 || found.is_null() {
        return None;
    }
    // SAFETY: on success `pw_name` points to a NUL-terminated string inside `buf`.
    Some(unsafe { CStr::from_ptr(pwd.pw_name) }.to_string_lossy().into_owned())
}
