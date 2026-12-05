//! Thin Win32 helpers: elevation, power status, power-mode overlay, autostart.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const AUTOSTART_TASK: &str = "KilJoy";

#[repr(C)]
pub struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn IsIconic(hwnd: *mut c_void) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
}

#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(process: *mut c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Argument telling a relaunched instance that the previous one is about to exit.
pub const RESTARTED_ARG: &str = "--restarted";

/// Relaunches KilJoy through the UAC prompt. Returns false if the user declined.
pub fn relaunch_elevated() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = wide(&exe.to_string_lossy());
    let op = wide("runas");
    let args = wide(RESTARTED_ARG);
    let code = unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), exe.as_ptr(), args.as_ptr(), std::ptr::null(), 1) };
    code > 32
}

/// Claims the single-instance lock. Returns false if another KilJoy is already running.
/// The handle is intentionally leaked so the lock lives as long as the process.
pub fn claim_single_instance() -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name = wide(r"Local\KilJoy.SingleInstance");
    let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    // A null handle means the mutex exists but belongs to a process we cannot open.
    !h.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

/// Restores and focuses an already-open KilJoy window. Returns false if none was found.
pub fn focus_window(title: &str) -> bool {
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    let title = wide(title);
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(hwnd);
    }
    true
}

pub struct PowerStatus {
    pub on_ac: bool,
    pub battery_pct: Option<u8>,
    pub battery_secs_left: Option<u32>,
}

pub fn power_status() -> PowerStatus {
    let mut s = SystemPowerStatus::default();
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return PowerStatus { on_ac: true, battery_pct: None, battery_secs_left: None };
    }
    let has_battery = s.battery_flag != 128 && s.battery_flag != 255;
    PowerStatus {
        on_ac: s.ac_line_status == 1,
        battery_pct: (has_battery && s.battery_life_percent <= 100).then_some(s.battery_life_percent),
        battery_secs_left: (s.battery_life_time != u32::MAX).then_some(s.battery_life_time),
    }
}

fn working_set_mb(process: *mut c_void) -> Option<f32> {
    let mut c = ProcessMemoryCounters { cb: std::mem::size_of::<ProcessMemoryCounters>() as u32, ..Default::default() };
    (unsafe { GetProcessMemoryInfo(process, &mut c, c.cb) } != 0).then(|| c.working_set_size as f32 / 1_048_576.0)
}

pub fn app_memory_mb() -> f32 {
    working_set_mb(unsafe { GetCurrentProcess() }).unwrap_or(0.0)
}

/// Working set of another process (None if it is protected or gone).
pub fn process_memory_mb(pid: u32) -> Option<f32> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    if pid == 0 {
        return None;
    }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let mb = working_set_mb(h);
    unsafe { CloseHandle(h) };
    mb
}

/// Windows 10/11 power mode slider ("Best power efficiency" ... "Best performance").
#[derive(Clone, Copy)]
pub enum PowerOverlay {
    Efficiency,
    Balanced,
    Performance,
}

pub fn set_power_overlay(overlay: PowerOverlay) -> Result<(), String> {
    let guid = match overlay {
        PowerOverlay::Efficiency => Guid(0x961cc777, 0x2547, 0x4f9d, [0x81, 0x74, 0x7d, 0x86, 0x18, 0x1b, 0x8a, 0x7a]),
        PowerOverlay::Balanced => Guid(0, 0, 0, [0; 8]),
        PowerOverlay::Performance => Guid(0xded574b5, 0x45a0, 0x4f42, [0x87, 0x37, 0x46, 0x34, 0x5c, 0x09, 0xc2, 0x38]),
    };
    // Undocumented export (used by the Windows power slider), so resolve it at runtime.
    type SetOverlay = unsafe extern "system" fn(*const Guid) -> u32;
    let set: SetOverlay = unsafe {
        let lib = LoadLibraryW(wide("powrprof.dll").as_ptr());
        let f = if lib.is_null() { std::ptr::null_mut() } else { GetProcAddress(lib, c"PowerSetActiveOverlayScheme".as_ptr().cast()) };
        if f.is_null() {
            return Err("Windows power modes are not available on this system".into());
        }
        std::mem::transmute::<*mut c_void, SetOverlay>(f)
    };
    match unsafe { set(&guid) } {
        0 => Ok(()),
        code => Err(format!("power mode error {code}")),
    }
}

/// Runs a console tool without flashing a window.
pub fn run_hidden(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("{program} exited with {}", out.status) } else { err })
    }
}

/// CPU turbo policy for the active power plan (0 = off, 1 = on, 2 = aggressive, 3 = efficient).
pub fn set_cpu_boost(mode: u8) -> Result<(), String> {
    let v = mode.to_string();
    for flag in ["/setacvalueindex", "/setdcvalueindex"] {
        run_hidden("powercfg", &[flag, "scheme_current", "sub_processor", "PERFBOOSTMODE", &v])?;
    }
    run_hidden("powercfg", &["/setactive", "scheme_current"]).map(drop)
}

/// Runs a PowerShell script hidden, returning its output.
pub fn run_powershell(script: &str) -> Result<String, String> {
    run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).map_err(|e| {
        if ["Access denied", "Access is denied", "0x80041003", "0x80070005"].iter().any(|s| e.contains(s)) {
            "access denied (run as administrator)".into()
        } else {
            e
        }
    })
}

pub enum TaskTrigger {
    /// Runs only when started explicitly (`schtasks /run`).
    OnDemand,
    /// Runs when the current user signs in.
    AtLogon,
}

/// Written into the description of every task KilJoy registers. Bump the format
/// when the task settings change so older tasks are re-registered on next launch.
const TASK_MARK: &str = "Registered by KilJoy (task format 2)";

/// Registers (or replaces) an elevated task that runs this exe on the user's desktop.
/// Unlike `schtasks /create` defaults it also starts on battery, is never stopped
/// when the laptop is unplugged or after 72 hours, runs at normal priority, and
/// allows parallel runs so every OMEN key press reaches KilJoy. Requires admin.
pub fn register_task(name: &str, args: &str, trigger: TaskTrigger) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string().replace('\'', "''");
    let trigger = match trigger {
        TaskTrigger::OnDemand => "",
        TaskTrigger::AtLogon => "-Trigger (New-ScheduledTaskTrigger -AtLogOn -User $user) ",
    };
    run_powershell(&format!(
        r#"$ErrorActionPreference = 'Stop'
$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$action = New-ScheduledTaskAction -Execute '{exe}' -Argument '{args}'
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -DontStopOnIdleEnd -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances Parallel -Priority 5
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
Register-ScheduledTask -TaskName '{name}' -Description '{TASK_MARK}' -Action $action {trigger}-Settings $settings -Principal $principal -Force | Out-Null"#
    ))
    .map(drop)
}

pub fn delete_task(name: &str) -> Result<(), String> {
    match run_hidden("schtasks", &["/delete", "/f", "/tn", name]) {
        Err(_) if query_task(name).is_none() => Ok(()),
        other => other.map(drop),
    }
}

pub struct TaskInfo {
    /// The program the task runs.
    pub exe: String,
    /// Registered by this exe, in the current task format.
    pub current: bool,
}

pub fn query_task(name: &str) -> Option<TaskInfo> {
    let xml = run_hidden("schtasks", &["/query", "/tn", name, "/xml"]).ok()?;
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = start + xml[start..].find("</Command>")?;
    let exe = xml[start..end].trim().trim_matches('"').to_string();
    let current = xml.contains(TASK_MARK)
        && std::env::current_exe().is_ok_and(|me| me.to_string_lossy().eq_ignore_ascii_case(&exe));
    Some(TaskInfo { exe, current })
}

/// Launch at sign-in with highest privileges via Task Scheduler (no UAC prompt each boot).
pub fn set_autostart(enable: bool) -> Result<(), String> {
    if enable {
        register_task(AUTOSTART_TASK, "--minimized", TaskTrigger::AtLogon)
    } else {
        delete_task(AUTOSTART_TASK)
    }
}

pub fn autostart_enabled() -> bool {
    query_task(AUTOSTART_TASK).is_some()
}

/// Re-registers the sign-in task when it was made by an older KilJoy or for another exe.
/// Returns true when it did.
pub fn refresh_autostart() -> Result<bool, String> {
    match query_task(AUTOSTART_TASK) {
        Some(task) if !task.current => set_autostart(true).map(|_| true),
        _ => Ok(false),
    }
}

/// Per-user data folder: %APPDATA%\KilJoy
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("KilJoy");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Static machine identity, read once at startup.
#[derive(Clone, Debug, Default)]
pub struct MachineInfo {
    pub manufacturer: String,
    pub model: String,
    pub board_id: String,
    pub bios_version: String,
    pub gpus: Vec<String>,
}

impl MachineInfo {
    pub fn is_victus(&self) -> bool {
        self.model.to_lowercase().contains("victus")
    }

    pub fn is_hp_gaming(&self) -> bool {
        let m = self.model.to_lowercase();
        m.contains("victus") || m.contains("omen")
    }

    pub fn query(con: &wmi::WMIConnection) -> Self {
        use std::collections::HashMap;
        use wmi::Variant;
        let rows = |q: &str| -> Vec<HashMap<String, Variant>> { con.raw_query(q).unwrap_or_default() };
        let text = |row: Option<&HashMap<String, Variant>>, key: &str| -> String {
            match row.and_then(|r| r.get(key)) {
                Some(Variant::String(s)) => s.trim().to_string(),
                _ => String::new(),
            }
        };
        let cs = rows("SELECT Manufacturer, Model FROM Win32_ComputerSystem");
        let board = rows("SELECT Product FROM Win32_BaseBoard");
        let bios = rows("SELECT SMBIOSBIOSVersion FROM Win32_BIOS");
        let gpus = rows("SELECT Name FROM Win32_VideoController");
        Self {
            manufacturer: text(cs.first(), "Manufacturer"),
            model: text(cs.first(), "Model"),
            board_id: text(board.first(), "Product"),
            bios_version: text(bios.first(), "SMBIOSBIOSVersion"),
            gpus: gpus.iter().map(|g| text(Some(g), "Name")).filter(|n| !n.is_empty()).collect(),
        }
    }
}
