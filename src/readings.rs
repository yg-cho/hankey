//! Readings only the menu bar form shows. The terminal form never constructs
//! `Readings`, so none of this runs there.

use std::ffi::{CStr, c_char, c_void};
use std::net::Ipv4Addr;
use std::{mem, ptr};

use crate::collect::Snapshot;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTicks {
    pub user: u32,
    pub system: u32,
    pub idle: u32,
    pub nice: u32,
}

/// Percent of all cores over one interval; the three parts add up to 100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuSplit {
    pub system: f64,
    pub user: f64,
    pub idle: f64,
}

impl CpuSplit {
    /// `None` when no tick passed between the two readings.
    pub fn between(before: CpuTicks, after: CpuTicks) -> Option<Self> {
        // The kernel counters are 32 bit and wrap.
        let user = f64::from(after.user.wrapping_sub(before.user))
            + f64::from(after.nice.wrapping_sub(before.nice));
        let system = f64::from(after.system.wrapping_sub(before.system));
        let idle = f64::from(after.idle.wrapping_sub(before.idle));
        let total = user + system + idle;
        (total > 0.0).then(|| Self {
            system: system * 100.0 / total,
            user: user * 100.0 / total,
            idle: idle * 100.0 / total,
        })
    }

    pub fn busy(&self) -> f64 {
        self.system + self.user
    }
}

/// Bytes, as Activity Monitor names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemSplit {
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
}

impl MemSplit {
    pub fn pressure_percent(&self, total: u64) -> Option<f64> {
        (total > 0).then(|| (self.wired + self.compressed) as f64 * 100.0 / total as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Adapter { charging: bool },
    Battery,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    pub charge: Option<f64>,
    pub source: Option<PowerSource>,
    /// Full charge capacity as a percent of design capacity, at most 100.
    pub health: Option<f64>,
    pub cycles: Option<u32>,
    pub celsius: Option<f64>,
}

/// Raw `AppleSmartBattery` registry values, each absent when the key is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatteryRegistry {
    pub current_capacity: Option<i64>,
    pub max_capacity: Option<i64>,
    pub design_capacity: Option<i64>,
    pub nominal_capacity: Option<i64>,
    pub cycle_count: Option<i64>,
    /// Hundredths of a degree Celsius.
    pub temperature: Option<i64>,
    pub external_connected: Option<bool>,
    pub is_charging: Option<bool>,
}

impl BatteryRegistry {
    pub fn battery(&self) -> Battery {
        let ratio = |part: Option<i64>, whole: Option<i64>| match (part, whole) {
            (Some(p), Some(w)) if p > 0 && w > 0 => Some(p as f64 * 100.0 / w as f64),
            _ => None,
        };
        Battery {
            charge: ratio(self.current_capacity, self.max_capacity).map(|c| c.min(100.0)),
            source: self.external_connected.map(|external| {
                if external {
                    PowerSource::Adapter {
                        charging: self.is_charging.unwrap_or(false),
                    }
                } else {
                    PowerSource::Battery
                }
            }),
            // System Information caps this at 100 too.
            health: ratio(self.nominal_capacity, self.design_capacity).map(|h| h.min(100.0)),
            cycles: self.cycle_count.and_then(|c| u32::try_from(c).ok()),
            celsius: self
                .temperature
                .filter(|&t| t != 0)
                .map(|t| t as f64 / 100.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    WiFi,
    Ethernet,
    Other,
}

impl LinkKind {
    /// `IFRTYPE_FUNCTIONAL_*` from `<net/if.h>`.
    pub fn from_functional_type(kind: u32) -> Self {
        match kind {
            2 => Self::Ethernet,
            3 => Self::WiFi,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub interface: String,
    pub kind: LinkKind,
    pub ipv4: Option<Ipv4Addr>,
}

pub struct Readings {
    host: libc::mach_port_t,
    last_ticks: Option<CpuTicks>,
}

impl Default for Readings {
    fn default() -> Self {
        Self::new()
    }
}

impl Readings {
    pub fn new() -> Self {
        #[allow(deprecated)]
        let host = unsafe { libc::mach_host_self() };
        Self {
            host,
            last_ticks: None,
        }
    }

    /// One mach call each; cheap enough for every tick.
    pub fn sample_split(&mut self, snap: &mut Snapshot) {
        match (self.last_ticks, cpu_ticks(self.host)) {
            (_, None) => {
                snap.cpu_split = None;
                self.last_ticks = None;
            }
            (Some(before), Some(after)) if before == after => {}
            (before, Some(after)) => {
                snap.cpu_split = before.and_then(|b| CpuSplit::between(b, after));
                self.last_ticks = Some(after);
            }
        }
        snap.mem_split = mem_split(self.host);
    }

    pub fn sample_slow(&mut self, snap: &mut Snapshot) {
        snap.battery = battery();
        snap.link = default_link();
    }
}

fn cpu_ticks(host: libc::mach_port_t) -> Option<CpuTicks> {
    let mut info: libc::host_cpu_load_info = unsafe { mem::zeroed() };
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    let rc = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            &mut info as *mut _ as libc::host_info_t,
            &mut count,
        )
    };
    let t = info.cpu_ticks;
    (rc == libc::KERN_SUCCESS).then_some(CpuTicks {
        user: t[libc::CPU_STATE_USER as usize],
        system: t[libc::CPU_STATE_SYSTEM as usize],
        idle: t[libc::CPU_STATE_IDLE as usize],
        nice: t[libc::CPU_STATE_NICE as usize],
    })
}

fn mem_split(host: libc::mach_port_t) -> Option<MemSplit> {
    let mut vm: libc::vm_statistics64 = unsafe { mem::zeroed() };
    let mut count = libc::HOST_VM_INFO64_COUNT;
    let rc = unsafe {
        libc::host_statistics64(
            host,
            libc::HOST_VM_INFO64,
            &mut vm as *mut _ as libc::host_info64_t,
            &mut count,
        )
    };
    if rc != libc::KERN_SUCCESS {
        return None;
    }
    let page = unsafe { libc::vm_page_size } as u64;
    // Activity Monitor's "App Memory" is anonymous pages minus purgeable ones.
    let app = u64::from(vm.internal_page_count.saturating_sub(vm.purgeable_count));
    Some(MemSplit {
        app: app * page,
        wired: u64::from(vm.wire_count) * page,
        compressed: u64::from(vm.compressor_page_count) * page,
    })
}

type CFTypeRef = *const c_void;
type CFIndex = isize;
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const CF_NUMBER_SINT64_TYPE: CFIndex = 4;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const c_char, encoding: u32) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetValue(number: CFTypeRef, kind: CFIndex, out: *mut c_void) -> u8;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
    fn CFDictionaryGetValue(dict: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CFTypeRef;
    fn IOServiceGetMatchingService(main_port: libc::mach_port_t, matching: CFTypeRef) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFTypeRef,
        alloc: CFTypeRef,
        options: u32,
    ) -> CFTypeRef;
    fn IOObjectRelease(object: u32) -> libc::kern_return_t;
}

/// An owned CoreFoundation object, released on drop.
struct Cf(CFTypeRef);

impl Cf {
    fn new(r: CFTypeRef) -> Option<Self> {
        (!r.is_null()).then(|| Self(r))
    }

    fn string(s: &CStr) -> Option<Self> {
        Self::new(unsafe {
            CFStringCreateWithCString(ptr::null(), s.as_ptr(), CF_STRING_ENCODING_UTF8)
        })
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

/// `value` is borrowed from its owner, so it is not released here.
fn cf_i64(value: CFTypeRef) -> Option<i64> {
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut n: i64 = 0;
    let ok = unsafe {
        CFNumberGetValue(
            value,
            CF_NUMBER_SINT64_TYPE,
            &mut n as *mut _ as *mut c_void,
        )
    };
    (ok != 0).then_some(n)
}

fn cf_bool(value: CFTypeRef) -> Option<bool> {
    if value.is_null() || unsafe { CFGetTypeID(value) != CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(value) } != 0)
}

fn dict_get(dict: &Cf, key: &CStr) -> CFTypeRef {
    match Cf::string(key) {
        Some(k) => unsafe { CFDictionaryGetValue(dict.0, k.0) },
        None => ptr::null(),
    }
}

struct Entry(u32);

impl Entry {
    fn property(&self, key: &CStr) -> Option<Cf> {
        let k = Cf::string(key)?;
        Cf::new(unsafe { IORegistryEntryCreateCFProperty(self.0, k.0, ptr::null(), 0) })
    }

    fn i64(&self, key: &CStr) -> Option<i64> {
        cf_i64(self.property(key)?.0)
    }

    fn bool(&self, key: &CStr) -> Option<bool> {
        cf_bool(self.property(key)?.0)
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        unsafe { IOObjectRelease(self.0) };
    }
}

fn battery() -> Option<Battery> {
    // The matching dictionary is consumed by the call.
    let matching = unsafe { IOServiceMatching(c"AppleSmartBattery".as_ptr()) };
    if matching.is_null() {
        return None;
    }
    let service = unsafe { IOServiceGetMatchingService(0, matching) };
    if service == 0 {
        return None;
    }
    let entry = Entry(service);
    if entry.bool(c"BatteryInstalled") == Some(false) {
        return None;
    }
    // On Apple silicon the capacities live in `BatteryData`, in mAh.
    let data = entry
        .property(c"BatteryData")
        .filter(|d| unsafe { CFGetTypeID(d.0) == CFDictionaryGetTypeID() });
    let from_data = |key: &CStr| data.as_ref().and_then(|d| cf_i64(dict_get(d, key)));
    let registry = BatteryRegistry {
        current_capacity: entry.i64(c"CurrentCapacity"),
        max_capacity: entry.i64(c"MaxCapacity"),
        design_capacity: from_data(c"DesignCapacity"),
        nominal_capacity: from_data(c"NominalChargeCapacity"),
        cycle_count: entry.i64(c"CycleCount"),
        temperature: entry.i64(c"Temperature"),
        external_connected: entry.bool(c"ExternalConnected"),
        is_charging: entry.bool(c"IsCharging"),
    };
    Some(registry.battery())
}

/// `_IOWR('i', 173, struct ifreq)` from `<sys/sockio.h>`.
const SIOCGIFFUNCTIONALTYPE: libc::c_ulong = 0xC020_69AD;

#[repr(C)]
struct IfReqFunctionalType {
    name: [c_char; libc::IFNAMSIZ],
    functional_type: u32,
    _pad: [u8; 12],
}

/// Closes the descriptor on drop.
struct Fd(libc::c_int);

impl Fd {
    fn open(domain: libc::c_int, kind: libc::c_int, protocol: libc::c_int) -> Option<Self> {
        let fd = unsafe { libc::socket(domain, kind, protocol) };
        (fd >= 0).then(|| Self(fd))
    }
}

impl Drop for Fd {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

fn default_link() -> Option<Link> {
    let index = default_route_index()?;
    let mut name = [0 as c_char; libc::IF_NAMESIZE];
    if unsafe { libc::if_indextoname(index.into(), name.as_mut_ptr()) }.is_null() {
        return None;
    }
    let interface = unsafe { CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    Some(Link {
        kind: functional_type(&name).map_or(LinkKind::Other, LinkKind::from_functional_type),
        ipv4: ipv4_of(&interface),
        interface,
    })
}

#[repr(C)]
struct RouteRequest {
    header: libc::rt_msghdr,
    dst: libc::sockaddr_in,
    reply_room: [u8; 512],
}

/// Asks the kernel routing table, as `route -n get default` does. The
/// routing socket talks to the kernel only; nothing goes on the wire.
fn default_route_index() -> Option<u16> {
    let sock = Fd::open(libc::PF_ROUTE, libc::SOCK_RAW, libc::AF_INET)?;
    let timeout = libc::timeval {
        tv_sec: 1,
        tv_usec: 0,
    };
    unsafe {
        libc::setsockopt(
            sock.0,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &timeout as *const _ as *const c_void,
            mem::size_of::<libc::timeval>() as libc::socklen_t,
        )
    };
    let pid = unsafe { libc::getpid() };
    let seq = 1;
    let mut msg: RouteRequest = unsafe { mem::zeroed() };
    let len = mem::size_of::<libc::rt_msghdr>() + mem::size_of::<libc::sockaddr_in>();
    msg.header.rtm_msglen = len as u16;
    msg.header.rtm_version = libc::RTM_VERSION as u8;
    msg.header.rtm_type = libc::RTM_GET as u8;
    msg.header.rtm_addrs = libc::RTA_DST;
    msg.header.rtm_pid = pid;
    msg.header.rtm_seq = seq;
    msg.dst.sin_len = mem::size_of::<libc::sockaddr_in>() as u8;
    msg.dst.sin_family = libc::AF_INET as u8;
    let written = unsafe { libc::write(sock.0, &msg as *const _ as *const c_void, len) };
    if written != len as isize {
        return None;
    }
    // Other routing messages share the socket; ours carries our pid and seq.
    loop {
        let n = unsafe {
            libc::read(
                sock.0,
                &mut msg as *mut _ as *mut c_void,
                mem::size_of::<RouteRequest>(),
            )
        };
        if n < mem::size_of::<libc::rt_msghdr>() as isize {
            return None;
        }
        if msg.header.rtm_pid == pid && msg.header.rtm_seq == seq {
            return (msg.header.rtm_errno == 0 && msg.header.rtm_index != 0)
                .then_some(msg.header.rtm_index);
        }
    }
}

fn functional_type(name: &[c_char; libc::IF_NAMESIZE]) -> Option<u32> {
    let sock = Fd::open(libc::AF_INET, libc::SOCK_DGRAM, 0)?;
    let mut req = IfReqFunctionalType {
        name: *name,
        functional_type: 0,
        _pad: [0; 12],
    };
    let rc = unsafe { libc::ioctl(sock.0, SIOCGIFFUNCTIONALTYPE, &mut req) };
    (rc == 0).then_some(req.functional_type)
}

fn ipv4_of(interface: &str) -> Option<Ipv4Addr> {
    let mut list: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut found = None;
    let mut cur = list;
    while let Some(ifa) = unsafe { cur.as_ref() } {
        let addr = ifa.ifa_addr;
        let is_v4 = !addr.is_null() && i32::from(unsafe { (*addr).sa_family }) == libc::AF_INET;
        if is_v4 && unsafe { CStr::from_ptr(ifa.ifa_name) }.to_bytes() == interface.as_bytes() {
            let sin = unsafe { &*(addr as *const libc::sockaddr_in) };
            found = Some(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)));
            break;
        }
        cur = ifa.ifa_next;
    }
    unsafe { libc::freeifaddrs(list) };
    found
}
