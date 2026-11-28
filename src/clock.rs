//! Step the Linux realtime clock, and turn NTP off so the step stays.
//!
//! Setting the clock needs root. The installed package lets the person at
//! the keyboard do that through polkit without a password. A session that
//! is not local still needs an administrator password.
//!
//! NTP cannot stay on. systemd-timesyncd (Debian's default) and chrony
//! pull the clock back to the network, often within a minute of a jump.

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
    let hms = Command::new("date")
        .env("TZ", zone)
        .arg("+%H:%M:%S")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 8)
        .unwrap_or_else(|| {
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

/// Add `delta_secs` to CLOCK_REALTIME. Positive moves the clock forward.
pub fn adjust_realtime(delta_secs: f64) -> Result<(), ClockError> {
    if !delta_secs.is_finite() || delta_secs.abs() > MAX_STEP_SECS {
        return Err(ClockError::Refused(format!(
            "Refusing a step of {delta_secs:+.3} s. DT corrections stay within ±{MAX_STEP_SECS:.0} s."
        )));
    }
    if delta_secs.abs() < 0.000_5 {
        return Ok(());
    }

    unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        if libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) != 0 {
            return Err(ClockError::Os(io::Error::last_os_error()));
        }
        let current = ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128;
        let shift = (delta_secs * 1e9).round() as i128;
        let next = current + shift;
        if next < 0 {
            return Err(ClockError::Refused("that step would move the clock before 1970".into()));
        }
        let sec = (next / 1_000_000_000) as libc::time_t;
        let nsec = (next % 1_000_000_000) as libc::c_long;
        let new_ts = libc::timespec { tv_sec: sec, tv_nsec: nsec };
        if libc::clock_settime(libc::CLOCK_REALTIME, &new_ts) != 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EPERM) {
                return Err(ClockError::Permission);
            }
            return Err(ClockError::Os(err));
        }
    }
    Ok(())
}

pub fn ntp_enabled() -> Option<bool> {
    let out = Command::new("timedatectl")
        .args(["show", "-p", "NTP", "--value"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    match String::from_utf8_lossy(&out.stdout).trim() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

pub fn set_ntp(on: bool) -> Result<(), String> {
    let out = Command::new("timedatectl")
        .args(["set-ntp", if on { "true" } else { "false" }])
        .output()
        .map_err(|e| format!("timedatectl: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "could not turn automatic time {}: {}",
            if on { "on" } else { "off" },
            err.trim()
        ))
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
    unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        if libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) != 0 {
            return Err(ClockError::Os(io::Error::last_os_error()));
        }
        let current = ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128;
        let shift = (delta_secs * 1e9).round() as i128;
        let next = current + shift;
        if next < 0 {
            return Err(ClockError::Refused("that step would move the clock before 1970".into()));
        }
        let sec = (next / 1_000_000_000) as libc::time_t;
        let nsec = (next % 1_000_000_000) as libc::c_long;
        let new_ts = libc::timespec { tv_sec: sec, tv_nsec: nsec };
        if libc::clock_settime(libc::CLOCK_REALTIME, &new_ts) != 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EPERM) {
                return Err(ClockError::Permission);
            }
            return Err(ClockError::Os(err));
        }
    }
    Ok(())
}

pub fn valid_timezone(zone: &str) -> bool {
    if zone.is_empty() || zone.len() > 64 || zone.contains('.') || zone.starts_with('/') {
        return false;
    }
    if !zone.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-')) {
        return false;
    }
    let path = std::path::Path::new("/usr/share/zoneinfo").join(zone);
    path.is_file()
}

pub fn system_timezone() -> String {
    if let Ok(out) = Command::new("timedatectl").args(["show", "-p", "Timezone", "--value"]).output() {
        if out.status.success() {
            let zone = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if valid_timezone(&zone) {
                return zone;
            }
        }
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        let text = target.to_string_lossy();
        if let Some(zone) = text.split("/zoneinfo/").nth(1) {
            if valid_timezone(zone) {
                return zone.to_string();
            }
        }
    }
    "UTC".into()
}

pub fn set_timezone(zone: &str) -> Result<(), String> {
    if !valid_timezone(zone) {
        return Err(format!("'{zone}' is not a time zone on this computer."));
    }
    let out = Command::new("timedatectl")
        .args(["set-timezone", zone])
        .output()
        .map_err(|e| format!("timedatectl: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("could not set the time zone: {}", err.trim()))
    }
}

fn run_helper(args: &[std::ffi::OsString]) -> Result<(), String> {
    if unsafe { libc::geteuid() } == 0 {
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
    if unsafe { libc::geteuid() } == 0 {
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
    run_helper(&args)?;
    Ok(describe_atomic(offset_secs, disable_ntp_first))
}

pub fn set_ntp_with_auth(on: bool) -> Result<(), String> {
    if ntp_enabled() == Some(on) {
        return Ok(());
    }
    if unsafe { libc::geteuid() } == 0 {
        return set_ntp(on);
    }
    run_helper(&[std::ffi::OsString::from("--ntp"), std::ffi::OsString::from(if on { "on" } else { "off" })])
}

pub fn set_timezone_with_auth(zone: &str) -> Result<(), String> {
    if !valid_timezone(zone) {
        return Err(format!("'{zone}' is not a time zone on this computer."));
    }
    if unsafe { libc::geteuid() } == 0 {
        return set_timezone(zone);
    }
    run_helper(&[std::ffi::OsString::from("--timezone"), std::ffi::OsString::from(zone)])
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
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("bandtime-setclock")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| std::path::PathBuf::from("/usr/bin/bandtime-setclock"))
}

/// Try a direct step (works as root). Otherwise ask polkit to run the helper.
pub fn apply_with_auth(delta_secs: f64, disable_ntp_first: bool) -> Result<String, String> {
    if !delta_secs.is_finite() || delta_secs.abs() > MAX_STEP_SECS {
        return Err(format!("Refusing a step of {delta_secs:+.3} s."));
    }
    if unsafe { libc::geteuid() } == 0 {
        apply_direct(delta_secs, disable_ntp_first).map_err(|e| e.to_string())?;
        return Ok(describe(delta_secs, disable_ntp_first));
    }

    let helper = helper_path();
    if !helper.exists() {
        return Err(format!(
            "Clock helper is not installed at {}. Install the BandTime package, or run as root.",
            helper.display()
        ));
    }
    let mut cmd = Command::new("pkexec");
    cmd.arg(&helper).arg("--offset").arg(format!("{delta_secs:.6}"));
    if disable_ntp_first {
        cmd.arg("--disable-ntp");
    }
    let out = cmd.output().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "pkexec is not installed. Install policykit-1, or run bandtime-setclock with sudo.".to_string()
        } else {
            format!("could not start pkexec: {e}")
        }
    })?;
    if out.status.success() {
        Ok(describe(delta_secs, disable_ntp_first))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let code = out.status.code();
        if code == Some(126) || code == Some(127) {
            return Err(if err.is_empty() {
                "Authentication was cancelled.".into()
            } else {
                err
            });
        }
        Err(if err.is_empty() {
            format!("clock helper failed ({})", out.status)
        } else {
            err
        })
    }
}

fn describe(delta_secs: f64, ntp: bool) -> String {
    let ms = delta_secs * 1000.0;
    let ntp = if ntp { " NTP was turned off." } else { "" };
    format!("Clock moved {ms:+.0} ms.{ntp}")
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
}
