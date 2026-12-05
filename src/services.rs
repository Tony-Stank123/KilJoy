//! Stops and restarts optional HP background services through the Win32
//! Service Control Manager. Memory figures are read from the live process.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

type Handle = *mut c_void;

const SC_MANAGER_CONNECT: u32 = 0x0001;
const SERVICE_QUERY_STATUS: u32 = 0x0004;
const SERVICE_START: u32 = 0x0010;
const SERVICE_STOP: u32 = 0x0020;
const SERVICE_CONTROL_STOP: u32 = 1;
const SC_STATUS_PROCESS_INFO: u32 = 0;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_SERVICE_ALREADY_RUNNING: u32 = 1056;
const ERROR_SERVICE_NOT_ACTIVE: u32 = 1062;

#[repr(C)]
#[derive(Default)]
struct ServiceStatusProcess {
    service_type: u32,
    current_state: u32,
    controls_accepted: u32,
    win32_exit_code: u32,
    service_specific_exit_code: u32,
    check_point: u32,
    wait_hint: u32,
    process_id: u32,
    service_flags: u32,
}

#[repr(C)]
#[derive(Default)]
struct ServiceStatus([u32; 7]);

#[link(name = "advapi32")]
extern "system" {
    fn OpenSCManagerW(machine: *const u16, db: *const u16, access: u32) -> Handle;
    fn OpenServiceW(scm: Handle, name: *const u16, access: u32) -> Handle;
    fn QueryServiceStatusEx(svc: Handle, level: u32, buf: *mut u8, size: u32, needed: *mut u32) -> i32;
    fn ControlService(svc: Handle, control: u32, status: *mut ServiceStatus) -> i32;
    fn StartServiceW(svc: Handle, argc: u32, argv: *const *const u16) -> i32;
    fn CloseServiceHandle(h: Handle) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NotInstalled,
    Stopped,
    Running,
    Pending,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::NotInstalled => "Not installed",
            State::Stopped => "Stopped",
            State::Running => "Running",
            State::Pending => "Changing…",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Service {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub state: State,
    pub memory_mb: Option<f32>,
}

/// Optional HP services. Hotkey, audio and display services are deliberately
/// excluded because Fn keys, sound or the panel depend on them.
const KNOWN: [(&str, &str, &str); 8] = [
    ("HpTouchpointAnalyticsService", "HP Insights Analytics", "Usage telemetry and diagnostics upload."),
    ("HPOmenCap", "HP OMEN HSA", "Background component for OMEN Gaming Hub."),
    ("HPAppHelperCap", "HP App Helper HSA", "Pushes HP app notifications and promotions."),
    ("HPDiagsCap", "HP Diagnostics HSA", "Scheduled hardware diagnostics scans."),
    ("HPNetworkCap", "HP Network HSA", "Network booster / traffic shaping helper."),
    ("HPSysInfoCap", "HP System Info HSA", "Collects system information for HP Support."),
    ("HP Comm Recover", "HP Comm Recovery", "Watchdog for the HP telemetry stack."),
    ("HPPrintScanDoctorService", "HP Print & Scan Doctor", "Printer troubleshooting helper."),
];

pub struct ServiceManager {
    pub services: Vec<Service>,
}

impl Default for ServiceManager {
    fn default() -> Self {
        let mut m = Self {
            services: KNOWN
                .iter()
                .map(|&(name, title, about)| Service { name, title, about, state: State::NotInstalled, memory_mb: None })
                .collect(),
        };
        m.refresh();
        m
    }
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

struct Scm(Handle);

impl Scm {
    fn open() -> Option<Self> {
        let h = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        (!h.is_null()).then_some(Self(h))
    }

    fn service(&self, name: &str, access: u32) -> Result<SvcHandle, u32> {
        let h = unsafe { OpenServiceW(self.0, wide(name).as_ptr(), access) };
        if h.is_null() {
            Err(unsafe { GetLastError() })
        } else {
            Ok(SvcHandle(h))
        }
    }
}

impl Drop for Scm {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

struct SvcHandle(Handle);

impl Drop for SvcHandle {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn query(h: &SvcHandle) -> Option<ServiceStatusProcess> {
    let mut s = ServiceStatusProcess::default();
    let mut needed = 0;
    let ok = unsafe {
        QueryServiceStatusEx(
            h.0,
            SC_STATUS_PROCESS_INFO,
            &mut s as *mut _ as *mut u8,
            std::mem::size_of::<ServiceStatusProcess>() as u32,
            &mut needed,
        )
    };
    (ok != 0).then_some(s)
}

fn describe(code: u32) -> String {
    match code {
        ERROR_ACCESS_DENIED => "access denied (run as administrator)".into(),
        1060 => "service not installed".into(),
        c => format!("Windows error {c}"),
    }
}

impl ServiceManager {
    pub fn refresh(&mut self) {
        let Some(scm) = Scm::open() else { return };
        for svc in &mut self.services {
            match scm.service(svc.name, SERVICE_QUERY_STATUS).ok().as_ref().and_then(query) {
                Some(s) => {
                    svc.state = match s.current_state {
                        1 => State::Stopped,
                        4 => State::Running,
                        _ => State::Pending,
                    };
                    svc.memory_mb = crate::platform::process_memory_mb(s.process_id);
                }
                None => {
                    svc.state = State::NotInstalled;
                    svc.memory_mb = None;
                }
            }
        }
    }

    pub fn installed(&self) -> impl Iterator<Item = &Service> {
        self.services.iter().filter(|s| s.state != State::NotInstalled)
    }

    pub fn running_memory_mb(&self) -> f32 {
        self.services.iter().filter(|s| s.state == State::Running).filter_map(|s| s.memory_mb).sum()
    }

    /// Starts or stops one service. Returns a human-readable result.
    pub fn set_running(&mut self, name: &str, run: bool) -> Result<String, String> {
        let scm = Scm::open().ok_or_else(|| "cannot open the Service Control Manager".to_string())?;
        let title = self.services.iter().find(|s| s.name == name).map(|s| s.title).unwrap_or(name);
        let access = SERVICE_QUERY_STATUS | if run { SERVICE_START } else { SERVICE_STOP };
        let h = scm.service(name, access).map_err(|c| format!("{title}: {}", describe(c)))?;
        let ok = unsafe {
            if run {
                StartServiceW(h.0, 0, std::ptr::null())
            } else {
                ControlService(h.0, SERVICE_CONTROL_STOP, &mut ServiceStatus::default())
            }
        };
        let result = if ok != 0 {
            Ok(format!("{title} {}", if run { "started" } else { "stopped" }))
        } else {
            match unsafe { GetLastError() } {
                ERROR_SERVICE_ALREADY_RUNNING if run => Ok(format!("{title} already running")),
                ERROR_SERVICE_NOT_ACTIVE if !run => Ok(format!("{title} already stopped")),
                c => Err(format!("{title}: {}", describe(c))),
            }
        };
        drop(h);
        drop(scm);
        self.refresh();
        result
    }

    /// Applies `run` to every installed service that is not already in that state.
    pub fn set_all(&mut self, run: bool) -> Vec<Result<String, String>> {
        let targets: Vec<&'static str> = self
            .services
            .iter()
            .filter(|s| s.state != State::NotInstalled && (s.state == State::Running) != run)
            .map(|s| s.name)
            .collect();
        targets.into_iter().map(|n| self.set_running(n, run)).collect()
    }
}
