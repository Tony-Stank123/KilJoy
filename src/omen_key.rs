//! Remaps the OMEN key (firmware WMI event `hpqBEvnt`, id 29 / data 0x21A5) to KilJoy.
//!
//! A permanent WMI subscription fires on the key press. WMI consumers run as
//! SYSTEM in session 0 and cannot show windows, so the consumer runs a
//! scheduled task, which launches KilJoy elevated on the user's desktop.

use crate::platform::{self, run_powershell, TaskTrigger};
use std::time::{Duration, Instant};

const TASK: &str = "KilJoy OMEN Key";
const SUBSCRIPTION: &str = "KilJoyOmenKey";
/// id 29 carries several keys (0x21A7 is Fn+Esc), so match the OMEN key's data too.
const EVENT_QUERY: &str = "SELECT * FROM hpqBEvnt WHERE eventId = 29 AND eventData = 8613";
/// OMEN Gaming Hub's window process.
const HUB_PROCESS: &str = "HP.Omen.OmenCommandCenter.exe";
pub const LAUNCH_ARG: &str = "--omen-key";

pub fn is_enabled() -> bool {
    platform::query_task(TASK).is_some()
}

/// Registers the hook unless it is fully in place and current: the task targets this
/// exe with the current settings, and the WMI filter, consumer and binding exist.
/// Returns true when something was (re)registered.
pub fn ensure_enabled() -> Result<bool, String> {
    if platform::query_task(TASK).is_some_and(|t| t.current) && subscription_current() {
        return Ok(false);
    }
    enable().map(|_| true)
}

/// Registers the key hook. Requires administrator rights.
pub fn enable() -> Result<(), String> {
    platform::register_task(TASK, LAUNCH_ARG, TaskTrigger::OnDemand)?;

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
    run_powershell(&script).map(drop).inspect_err(|_| {
        let _ = platform::delete_task(TASK);
    })
}

/// Removes the key hook, giving the OMEN key back to HP.
pub fn disable() -> Result<(), String> {
    run_powershell(&remove_script())?;
    platform::delete_task(TASK)
}

/// True when the WMI filter (with the current query) is bound to a consumer.
fn subscription_current() -> bool {
    let script = format!(
        r#"$ns = 'root\subscription'
$f = Get-WmiObject -Namespace $ns -Class __EventFilter -Filter "Name='{SUBSCRIPTION}'"
$b = @(Get-WmiObject -Namespace $ns -Class __FilterToConsumerBinding | Where-Object {{ $_.Filter -like '*{SUBSCRIPTION}*' -and $_.Consumer -like '*{SUBSCRIPTION}*' }})
if ($f -and $f.Query -eq '{EVENT_QUERY}' -and $b.Count -gt 0) {{ 'ok' }}"#
    );
    run_powershell(&script).is_ok_and(|out| out.trim() == "ok")
}

fn remove_script() -> String {
    format!(
        r#"$ns = 'root\subscription'
Get-WmiObject -Namespace $ns -Class __FilterToConsumerBinding | Where-Object {{ $_.Filter -like '*{SUBSCRIPTION}*' }} | Remove-WmiObject
Get-WmiObject -Namespace $ns -Class CommandLineEventConsumer -Filter "Name='{SUBSCRIPTION}'" | Remove-WmiObject
Get-WmiObject -Namespace $ns -Class __EventFilter -Filter "Name='{SUBSCRIPTION}'" | Remove-WmiObject"#
    )
}

/// Called right after an OMEN key launch: for `window`, closes OMEN Gaming Hub
/// whenever HP's own key handler opens it, then calls `after_close` (to bring
/// KilJoy back to the front).
pub fn suppress_hub(window: Duration, after_close: impl Fn()) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    let until = Instant::now() + window;
    while Instant::now() < until {
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let mut closed = false;
        for p in sys.processes().values() {
            if p.name().eq_ignore_ascii_case(HUB_PROCESS) {
                closed |= p.kill();
            }
        }
        if closed {
            after_close();
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
