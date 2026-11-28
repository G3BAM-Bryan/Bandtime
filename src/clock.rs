//! Step the system clock, and turn automatic time off so the step stays.
//!
//! Linux: the installed package lets the person at the keyboard do this
//! through polkit with no password. A session that is not local still needs
//! an administrator password.
//!
//! Windows and macOS: BandTime asks the operating system to approve the
//! change (the administrator prompt). Keep `bandtime-setclock` in the same
//! folder as BandTime.
//!
//! Automatic time cannot stay on. It pulls the clock back to the network.

use std::io;
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_STEP_SECS: f64 = 2.0;

/// Clock time as HH:MM:SS in `zone`, plus the zone name to show under it.
/// The computer clock is what BandTime keeps aligned with atomic time.
/// The zone is only how that instant is written for the place in Settings.
pub fn format_zoned_hms(zone: &str) -> (String, String) {
    let zone = if zone.is_empty() { "UTC" } else { zone };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    static CACHE: Mutex<(u64, String, String)> = Mutex::new((u64::MAX, String::new(), String::new()));
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.0 == now && cache.1 == zone {
        return (cache.2.clone(), zone.to_string());
    }
    let hms = zoned_hms(zone, now).unwrap_or_else(|| {
        let s = now % 86_400;
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    });
    *cache = (now, zone.to_string(), hms.clone());
    (hms, zone.to_string())
}

#[derive(Debug)]
pub enum ClockError {
    Permission,
    Refused(String),
    Os(io::Error),
    Auth(String),
}

impl std::fmt::Display for ClockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClockError::Permission => write!(f, "permission denied"),
            ClockError::Refused(s) => write!(f, "{s}"),
            ClockError::Os(e) => write!(f, "{e}"),
            ClockError::Auth(s) => write!(f, "{s}"),
        }
    }
}

/// Add `delta_secs` to the system clock. Positive moves the clock forward.
pub fn adjust_realtime(delta_secs: f64) -> Result<(), ClockError> {
    step_clock(delta_secs, MAX_STEP_SECS)
}

pub fn ntp_enabled() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("timedatectl")
            .args(["show", "-p", "NTP", "--value"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return match String::from_utf8_lossy(&out.stdout).trim() {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        };
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("systemsetup").arg("-getusingnetworktime").output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        if text.contains("on") {
            return Some(true);
        }
        if text.contains("off") {
            return Some(false);
        }
        None
    }
    #[cfg(windows)]
    {
        let out = Command::new("sc").args(["query", "w32time"]).output().ok()?;
        if !out.status.success() {
            return Some(false);
        }
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_uppercase();
        Some(text.contains("RUNNING"))
    }
}

pub fn set_ntp(on: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("timedatectl")
            .args(["set-ntp", if on { "true" } else { "false" }])
            .output()
            .map_err(|e| format!("timedatectl: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "could not turn automatic time {}: {}",
            if on { "on" } else { "off" },
            err.trim()
        ));
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("systemsetup")
            .args(["-setusingnetworktime", if on { "on" } else { "off" }])
            .output()
            .map_err(|e| format!("systemsetup: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "could not turn automatic time {}: {}",
                if on { "on" } else { "off" },
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
    #[cfg(windows)]
    {
        let script = if on {
            "Set-Service w32time -StartupType Manual -ErrorAction SilentlyContinue; Start-Service w32time"
        } else {
            "Stop-Service w32time -Force -ErrorAction SilentlyContinue; Set-Service w32time -StartupType Disabled"
        };
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .map_err(|e| format!("powershell: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "could not turn automatic time {}: {}",
                if on { "on" } else { "off" },
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

pub fn disable_ntp() -> Result<(), String> {
    set_ntp(false)
}

/// A step from an atomic server. Much wider than a band correction, still bounded.
pub fn adjust_realtime_large(delta_secs: f64) -> Result<(), ClockError> {
    if !delta_secs.is_finite() || delta_secs.abs() > crate::atomic::MAX_STEP_SECS {
        return Err(ClockError::Refused(format!(
            "Refusing a step of {delta_secs:+.1} s. Atomic corrections stay within a week."
        )));
    }
    if delta_secs.abs() < 0.000_5 {
        return Ok(());
    }
    step_clock(delta_secs, crate::atomic::MAX_STEP_SECS)
}

pub fn valid_timezone(zone: &str) -> bool {
    if zone.is_empty() || zone.len() > 64 || zone.contains('.') || zone.starts_with('/') {
        return false;
    }
    if !zone.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-')) {
        return false;
    }
    #[cfg(unix)]
    {
        if std::path::Path::new("/usr/share/zoneinfo").join(zone).is_file() {
            return true;
        }
        if std::path::Path::new("/var/db/timezone/zoneinfo").join(zone).is_file() {
            return true;
        }
        let have_db = std::path::Path::new("/usr/share/zoneinfo").is_dir()
            || std::path::Path::new("/var/db/timezone/zoneinfo").is_dir();
        return !have_db;
    }
    #[cfg(windows)]
    {
        true
    }
}

pub fn system_timezone() -> String {
    #[cfg(target_os = "linux")]
    if let Ok(out) = Command::new("timedatectl").args(["show", "-p", "Timezone", "--value"]).output() {
        if out.status.success() {
            let zone = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if valid_timezone(&zone) {
                return zone;
            }
        }
    }
    #[cfg(unix)]
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        let text = target.to_string_lossy();
        if let Some(zone) = text.split("/zoneinfo/").nth(1) {
            if valid_timezone(zone) {
                return zone.to_string();
            }
        }
    }
    #[cfg(windows)]
    if let Some(zone) = windows_iana_zone() {
        return zone;
    }
    "UTC".into()
}

pub fn set_timezone(zone: &str) -> Result<(), String> {
    if !valid_timezone(zone) {
        return Err(format!("'{zone}' is not a time zone on this computer."));
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("timedatectl")
            .args(["set-timezone", zone])
            .output()
            .map_err(|e| format!("timedatectl: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("could not set the time zone: {}", err.trim()));
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("systemsetup")
            .args(["-settimezone", zone])
            .output()
            .map_err(|e| format!("systemsetup: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        return Err(format!(
            "could not set the time zone: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    #[cfg(windows)]
    {
        let Some(windows_id) = iana_to_windows(zone) else {
            return Err(format!("Windows does not have a matching zone for {zone}."));
        };
        let out = Command::new("tzutil")
            .args(["/s", windows_id])
            .output()
            .map_err(|e| format!("tzutil: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "could not set the time zone: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

#[cfg(target_os = "linux")]
fn run_helper(args: &[std::ffi::OsString]) -> Result<(), String> {
    if is_elevated() {
        return Err("helper path used as root".into());
    }
    let helper = helper_path();
    if !helper.exists() {
        return Err(format!(
            "Clock helper is not installed at {}. Install the BandTime package, or run as root.",
            helper.display()
        ));
    }
    let mut cmd = Command::new("pkexec");
    cmd.arg(&helper);
    cmd.args(args);
    let out = cmd.output().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "pkexec is not installed. Install polkit, or run bandtime-setclock with sudo.".to_string()
        } else {
            format!("could not start pkexec: {e}")
        }
    })?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let code = out.status.code();
        if code == Some(126) || code == Some(127) {
            return Err(if err.is_empty() { "Authentication was cancelled.".into() } else { err });
        }
        Err(if err.is_empty() { format!("clock helper failed ({})", out.status) } else { err })
    }
}

/// Set the clock from an already measured atomic offset. Turns NTP off first when asked.
pub fn apply_atomic_step(offset_secs: f64, timezone: &str, disable_ntp_first: bool) -> Result<String, String> {
    if !offset_secs.is_finite() || offset_secs.abs() > crate::atomic::MAX_STEP_SECS {
        return Err(format!("Refusing an atomic step of {offset_secs:+.1} s."));
    }
    if is_elevated() {
        if disable_ntp_first {
            disable_ntp()?;
        }
        if !timezone.is_empty() {
            set_timezone(timezone)?;
        }
        adjust_realtime_large(offset_secs).map_err(|e| e.to_string())?;
        return Ok(describe_atomic(offset_secs, disable_ntp_first));
    }
    let mut args = vec![std::ffi::OsString::from("--atomic-step"), format!("{offset_secs:.6}").into()];
    if disable_ntp_first {
        args.push("--disable-ntp".into());
    }
    if !timezone.is_empty() {
        if !valid_timezone(timezone) {
            return Err(format!("'{timezone}' is not a time zone on this computer."));
        }
        args.push("--timezone".into());
        args.push(timezone.into());
    }
    ask_privileged(&args)?;
    Ok(describe_atomic(offset_secs, disable_ntp_first))
}

pub fn set_ntp_with_auth(on: bool) -> Result<(), String> {
    if ntp_enabled() == Some(on) {
        return Ok(());
    }
    if is_elevated() {
        return set_ntp(on);
    }
    ask_privileged(&[std::ffi::OsString::from("--ntp"), std::ffi::OsString::from(if on { "on" } else { "off" })])
}

pub fn set_timezone_with_auth(zone: &str) -> Result<(), String> {
    if !valid_timezone(zone) {
        return Err(format!("'{zone}' is not a time zone on this computer."));
    }
    if is_elevated() {
        return set_timezone(zone);
    }
    ask_privileged(&[std::ffi::OsString::from("--timezone"), std::ffi::OsString::from(zone)])
}

fn describe_atomic(delta_secs: f64, ntp_off: bool) -> String {
    let ms = delta_secs * 1000.0;
    let way = if delta_secs >= 0.0 { "slow" } else { "fast" };
    let ntp = if ntp_off {
        " Automatic time is off until BandTime closes."
    } else {
        ""
    };
    if ms.abs() >= 1000.0 {
        format!("Clock was {:+.1} s {way}, and is now set from atomic time.{ntp}", delta_secs)
    } else {
        format!("Clock was {ms:+.0} ms {way}, and is now set from atomic time.{ntp}")
    }
}

/// Privileged path used by `bandtime-setclock`. Never calls pkexec.
pub fn apply_direct(delta_secs: f64, disable_ntp_first: bool) -> Result<(), ClockError> {
    if disable_ntp_first {
        disable_ntp().map_err(ClockError::Auth)?;
    }
    adjust_realtime(delta_secs)
}

pub fn helper_path() -> std::path::PathBuf {
    let name = if cfg!(windows) {
        "bandtime-setclock.exe"
    } else {
        "bandtime-setclock"
    };
    if let Some(path) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
    {
        if path.exists() {
            return path;
        }
    }
    if cfg!(target_os = "linux") {
        std::path::PathBuf::from("/usr/bin/bandtime-setclock")
    } else {
        std::path::PathBuf::from(name)
    }
}

/// Try a direct step (works as root). Otherwise ask polkit to run the helper.
pub fn apply_with_auth(delta_secs: f64, disable_ntp_first: bool) -> Result<String, String> {
    if !delta_secs.is_finite() || delta_secs.abs() > MAX_STEP_SECS {
        return Err(format!("Refusing a step of {delta_secs:+.3} s."));
    }
    if is_elevated() {
        apply_direct(delta_secs, disable_ntp_first).map_err(|e| e.to_string())?;
        return Ok(describe(delta_secs, disable_ntp_first));
    }

    let mut args = vec![
        std::ffi::OsString::from("--offset"),
        format!("{delta_secs:.6}").into(),
    ];
    if disable_ntp_first {
        args.push("--disable-ntp".into());
    }
    ask_privileged(&args)?;
    Ok(describe(delta_secs, disable_ntp_first))
}

fn describe(delta_secs: f64, ntp: bool) -> String {
    let ms = delta_secs * 1000.0;
    let ntp = if ntp { " NTP was turned off." } else { "" };
    format!("Clock moved {ms:+.0} ms.{ntp}")
}

fn step_clock(delta: f64, limit: f64) -> Result<(), ClockError> {
    if !delta.is_finite() || delta.abs() > limit {
        return Err(ClockError::Refused(format!("Refusing a step of {delta:+.3} s.")));
    }
    if delta.abs() < 0.000_5 {
        return Ok(());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| ClockError::Os(io::Error::other(e)))?;
    let next = now.as_nanos() as i128 + (delta * 1_000_000_000.0) as i128;
    if next < 0 {
        return Err(ClockError::Refused("Refusing to set the clock before 1970.".into()));
    }
    set_clock_ns(next as u64)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn set_clock_ns(ns: u64) -> Result<(), ClockError> {
    let ts = libc::timespec {
        tv_sec: (ns / 1_000_000_000) as libc::time_t,
        tv_nsec: (ns % 1_000_000_000) as libc::c_long,
    };
    let rc = unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &ts) };
    if rc == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::EPERM) || err.raw_os_error() == Some(libc::EACCES) {
        Err(ClockError::Permission)
    } else {
        Err(ClockError::Os(err))
    }
}

#[cfg(windows)]
fn set_clock_ns(ns: u64) -> Result<(), ClockError> {
    let secs = (ns / 1_000_000_000) as i64;
    let millis = ((ns % 1_000_000_000) / 1_000_000) as u16;
    let (year, month, day, hour, minute, second) = civil_from_unix(secs);
    if !(1970..=9999).contains(&year) {
        return Err(ClockError::Refused("That date is outside the range Windows can set.".into()));
    }
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SetSystemTime(time: *const SystemTime) -> i32;
        fn GetLastError() -> u32;
    }
    let stamp = SystemTime {
        year: year as u16,
        month: month as u16,
        day_of_week: 0,
        day: day as u16,
        hour: hour as u16,
        minute: minute as u16,
        second: second as u16,
        milliseconds: millis,
    };
    let ok = unsafe { SetSystemTime(&stamp) };
    if ok != 0 {
        return Ok(());
    }
    let code = unsafe { GetLastError() };
    if code == 5 || code == 1314 {
        Err(ClockError::Permission)
    } else {
        Err(ClockError::Os(io::Error::from_raw_os_error(code as i32)))
    }
}

fn is_elevated() -> bool {
    #[cfg(unix)]
    {
        return unsafe { libc::geteuid() == 0 };
    }
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn IsUserAnAdmin() -> i32;
        }
        return unsafe { IsUserAnAdmin() != 0 };
    }
}

fn ask_privileged(args: &[std::ffi::OsString]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        return run_helper(args);
    }
    #[cfg(target_os = "macos")]
    {
        return osascript_admin(args);
    }
    #[cfg(windows)]
    {
        return runas_admin(args);
    }
}

#[cfg(target_os = "macos")]
fn osascript_admin(args: &[std::ffi::OsString]) -> Result<(), String> {
    let helper = helper_path();
    if !helper.exists() {
        return Err("Keep bandtime and bandtime-setclock in the same folder, then try again.".into());
    }
    let mut command = shell_quote(&helper.to_string_lossy());
    for arg in args {
        command.push(' ');
        command.push_str(&shell_quote(&arg.to_string_lossy()));
    }
    let script = format!(
        "do shell script \"{}\" with administrator privileges",
        command.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("could not ask macOS for permission: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let low = err.to_ascii_lowercase();
    if low.contains("cancel") || low.contains("(-128)") {
        Err("Authentication was cancelled.".into())
    } else if err.trim().is_empty() {
        Err("macOS did not change the clock. Approve the administrator prompt, and keep bandtime-setclock in the same folder as bandtime.".into())
    } else {
        Err(err.trim().to_string())
    }
}

#[cfg(target_os = "macos")]
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn runas_admin(args: &[std::ffi::OsString]) -> Result<(), String> {
    let helper = helper_path();
    if !helper.exists() {
        return Err(
            "Unzip bandtime.exe and bandtime-setclock.exe into the same folder, then try again.".into(),
        );
    }
    let listed = if args.is_empty() {
        "@()".to_string()
    } else {
        let parts: Vec<String> = args.iter().map(|arg| powershell_quote(&arg.to_string_lossy())).collect();
        format!("@({})", parts.join(","))
    };
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -Wait -PassThru -WindowStyle Hidden; if ($null -eq $p) {{ exit 1 }}; exit $p.ExitCode",
        powershell_quote(&helper.to_string_lossy()),
        listed
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map_err(|e| format!("could not ask Windows for permission: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let low = err.to_ascii_lowercase();
    if low.contains("cancel") || out.status.code() == Some(1223) {
        Err("Authentication was cancelled.".into())
    } else {
        Err(
            "Windows did not change the clock. Approve the administrator prompt, and keep bandtime-setclock.exe in the same folder as bandtime.exe."
                .into(),
        )
    }
}

#[cfg(windows)]
fn powershell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(unix)]
fn zoned_hms(zone: &str, _now: u64) -> Option<String> {
    let out = Command::new("date").env("TZ", zone).arg("+%H:%M:%S").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    if text.len() == 8 { Some(text.to_string()) } else { None }
}

#[cfg(windows)]
fn zoned_hms(zone: &str, now: u64) -> Option<String> {
    let offset = windows_zone_offset_secs(zone)?;
    let local = (now as i64).checked_add(offset)?;
    if local < 0 {
        return None;
    }
    let s = (local as u64) % 86_400;
    Some(format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60))
}

#[cfg(windows)]
fn windows_zone_offset_secs(zone: &str) -> Option<i64> {
    struct Hit {
        zone: String,
        offset: i64,
        at: std::time::Instant,
    }
    static CACHE: Mutex<Option<Hit>> = Mutex::new(None);
    let mut guard = CACHE.lock().ok()?;
    if let Some(hit) = guard.as_ref() {
        if hit.zone == zone && hit.at.elapsed() < std::time::Duration::from_secs(60) {
            return Some(hit.offset);
        }
    }
    let id = iana_to_windows(zone).unwrap_or(zone);
    let script = format!(
        "[int][TimeZoneInfo]::FindSystemTimeZoneById('{}').GetUtcOffset([DateTime]::UtcNow).TotalSeconds",
        id.replace('\'', "''")
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let offset = text.trim().parse().ok()?;
    *guard = Some(Hit { zone: zone.to_string(), offset, at: std::time::Instant::now() });
    Some(offset)
}

#[cfg(any(windows, test))]
fn iana_to_windows(zone: &str) -> Option<&'static str> {
    Some(match zone {
        "UTC" | "Etc/UTC" | "Etc/GMT" | "Atlantic/Reykjavik" => "UTC",
        "Europe/London" | "Europe/Dublin" | "Europe/Lisbon" | "GB" => "GMT Standard Time",
        "Europe/Paris" | "Europe/Brussels" | "Europe/Madrid" | "Europe/Amsterdam" => "Romance Standard Time",
        "Europe/Berlin" | "Europe/Rome" | "Europe/Zurich" | "Europe/Stockholm" | "Europe/Oslo"
        | "Europe/Copenhagen" | "Europe/Vienna" | "Europe/Prague" | "Europe/Warsaw" => "W. Europe Standard Time",
        "Europe/Helsinki" | "Europe/Athens" | "Europe/Bucharest" => "GTB Standard Time",
        "Europe/Moscow" => "Russian Standard Time",
        "America/New_York" | "America/Toronto" => "Eastern Standard Time",
        "America/Chicago" => "Central Standard Time",
        "America/Denver" => "Mountain Standard Time",
        "America/Los_Angeles" | "America/Vancouver" => "Pacific Standard Time",
        "America/Sao_Paulo" => "E. South America Standard Time",
        "America/Argentina/Buenos_Aires" | "America/Buenos_Aires" => "Argentina Standard Time",
        "Pacific/Honolulu" => "Hawaiian Standard Time",
        "Asia/Dubai" => "Arabian Standard Time",
        "Asia/Kolkata" | "Asia/Calcutta" => "India Standard Time",
        "Asia/Singapore" | "Asia/Hong_Kong" | "Asia/Shanghai" => "Singapore Standard Time",
        "Asia/Tokyo" => "Tokyo Standard Time",
        "Australia/Perth" => "W. Australia Standard Time",
        "Australia/Sydney" => "AUS Eastern Standard Time",
        "Pacific/Auckland" => "New Zealand Standard Time",
        _ => return None,
    })
}

#[cfg(any(windows, test))]
fn windows_to_iana(name: &str) -> Option<&'static str> {
    Some(match name.trim() {
        "UTC" => "UTC",
        "GMT Standard Time" => "Europe/London",
        "Romance Standard Time" => "Europe/Paris",
        "W. Europe Standard Time" => "Europe/Berlin",
        "GTB Standard Time" => "Europe/Helsinki",
        "Russian Standard Time" => "Europe/Moscow",
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "Pacific Standard Time" => "America/Los_Angeles",
        "E. South America Standard Time" => "America/Sao_Paulo",
        "Argentina Standard Time" => "America/Argentina/Buenos_Aires",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Arabian Standard Time" => "Asia/Dubai",
        "India Standard Time" => "Asia/Kolkata",
        "Singapore Standard Time" => "Asia/Singapore",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "W. Australia Standard Time" => "Australia/Perth",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "New Zealand Standard Time" => "Pacific/Auckland",
        _ => return None,
    })
}

#[cfg(windows)]
fn windows_iana_zone() -> Option<String> {
    let out = Command::new("tzutil").arg("/g").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8(out.stdout).ok()?;
    windows_to_iana(name.trim()).map(str::to_string)
}

#[cfg(any(windows, test))]
fn civil_from_unix(secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    let tod = secs.rem_euclid(86_400) as u32;
    (year as i32, month as u32, day as u32, tod / 3600, (tod % 3600) / 60, tod % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_large_steps_without_touching_the_clock() {
        let err = adjust_realtime(5.0).unwrap_err();
        assert!(matches!(err, ClockError::Refused(_)));
    }

    #[test]
    fn sub_millisecond_is_a_noop() {
        assert!(adjust_realtime(0.0).is_ok());
        assert!(adjust_realtime(0.000_1).is_ok());
    }

    #[test]
    fn civil_dates_match_known_utc_instants() {
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil_from_unix(1_700_000_000), (2023, 11, 14, 22, 13, 20));
    }

    #[test]
    fn windows_zone_names_round_trip_the_common_list() {
        assert_eq!(iana_to_windows("Europe/London"), Some("GMT Standard Time"));
        assert_eq!(windows_to_iana("Pacific Standard Time"), Some("America/Los_Angeles"));
        assert_eq!(iana_to_windows("Asia/Shanghai"), Some("Singapore Standard Time"));
        assert_eq!(iana_to_windows("Mars/Olympus"), None);
        assert_eq!(windows_to_iana("Not a real zone"), None);
    }
}
