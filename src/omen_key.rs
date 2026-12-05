//! Remaps the OMEN key (firmware WMI event `hpqBEvnt`, id 29 / data 0x21A5) to KilJoy.
//!
//! A permanent WMI subscription fires on the key press. WMI consumers run as
//! SYSTEM in session 0 and cannot show windows, so the consumer runs a
//! scheduled task, which launches KilJoy elevated on the user's desktop.

use crate::platform::run_hidden;
use std::time::{Duration, Instant};

const TASK: &str = "KilJoy OMEN Key";
const SUBSCRIPTION: &str = "KilJoyOmenKey";
const EVENT_QUERY: &str = "SELECT * FROM hpqBEvnt WHERE eventId = 29 AND eventData = 8613";
/// OMEN Gaming Hub's window process.
const HUB_PROCESS: &str = "HP.Omen.OmenCommandCenter.exe";
pub const LAUNCH_ARG: &str = "--omen-key";

pub fn is_enabled() -> bool {
    run_hidden("schtasks", &["/query", "/tn", TASK]).is_ok()
}

/// Registers the key hook. Requires administrator rights.
pub fn enable() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = format!("\"{}\" {LAUNCH_ARG}", exe.display());
    // On-demand task: runs only when triggered, interactively, with highest privileges.
    run_hidden(
        "schtasks",
        &["/create", "/f", "/tn", TASK, "/tr", &target, "/sc", "once", "/st", "00:00", "/rl", "highest"],
    )?;

    let schtasks = format!("{}\\System32\\schtasks.exe", std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()));
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
{remove}
$ns = 'root\subscription'
$f = Set-WmiInstance -Namespace $ns -Class __EventFilter -Arguments @{{
    Name = '{SUBSCRIPTION}'; EventNamespace = 'root\wmi'; QueryLanguage = 'WQL'; Query = '{EVENT_QUERY}' }}
$c = Set-WmiInstance -Namespace $ns -Class CommandLineEventConsumer -Arguments @{{
    Name = '{SUBSCRIPTION}'; ExecutablePath = '{schtasks}'; CommandLineTemplate = '"{schtasks}" /run /tn "{TASK}"' }}
Set-WmiInstance -Namespace $ns -Class __FilterToConsumerBinding -Arguments @{{ Filter = $f; Consumer = $c }} | Out-Null"#,
        remove = remove_script()
    );
    run_powershell(&script).inspect_err(|_| {
        let _ = run_hidden("schtasks", &["/delete", "/f", "/tn", TASK]);
    })
}

/// Removes the key hook, giving the OMEN key back to HP.
pub fn disable() -> Result<(), String> {
    run_powershell(&remove_script())?;
    match run_hidden("schtasks", &["/delete", "/f", "/tn", TASK]) {
        Ok(_) => Ok(()),
        Err(_) if !is_enabled() => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_script() -> String {
    format!(
        r#"$ns = 'root\subscription'
Get-WmiObject -Namespace $ns -Class __FilterToConsumerBinding | Where-Object {{ $_.Filter -like '*{SUBSCRIPTION}*' }} | Remove-WmiObject
Get-WmiObject -Namespace $ns -Class CommandLineEventConsumer -Filter "Name='{SUBSCRIPTION}'" | Remove-WmiObject
Get-WmiObject -Namespace $ns -Class __EventFilter -Filter "Name='{SUBSCRIPTION}'" | Remove-WmiObject"#
    )
}

fn run_powershell(script: &str) -> Result<(), String> {
    run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .map(drop)
        .map_err(|e| if e.contains("Access denied") || e.contains("0x80041003") { "access denied (run as administrator)".into() } else { e })
}

/// Called right after an OMEN key launch: closes OMEN Gaming Hub if HP's handler opens it.
pub fn suppress_hub(window: Duration) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    let until = Instant::now() + window;
    while Instant::now() < until {
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        for p in sys.processes().values() {
            if p.name().eq_ignore_ascii_case(HUB_PROCESS) {
                p.kill();
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
