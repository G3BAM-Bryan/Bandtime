//! A small SNTP query. No extra crates: one UDP packet to an NTP pool.
//!
//! The offset is how many seconds to add to this computer's clock so it
//! matches the server. Positive means the computer is behind.

use std::net::{ToSocketAddrs, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Refuse an atomic step bigger than this. A wild reply must not jump the clock.
pub const MAX_STEP_SECS: f64 = 7.0 * 24.0 * 3600.0;

const NTP_UNIX_DELTA: f64 = 2_208_988_800.0;

#[derive(Clone, Debug)]
pub struct Sample {
    pub offset_secs: f64,
    pub server: String,
}

pub fn query(timezone: &str) -> Result<Sample, String> {
    let mut hosts = Vec::new();
    let regional = pool_for_zone(timezone);
    hosts.push(regional);
    for extra in ["pool.ntp.org", "time.cloudflare.com"] {
        if !hosts.iter().any(|h| *h == extra) {
            hosts.push(extra);
        }
    }
    let mut last = String::from("no time server was tried");
    for host in hosts {
        match query_host(host) {
            Ok(offset_secs) => {
                return Ok(Sample {
                    offset_secs,
                    server: host.to_string(),
                });
            }
            Err(err) => last = format!("{host}: {err}"),
        }
    }
    Err(format!(
        "Could not reach an atomic time server. {last}. The clock was left as it is."
    ))
}

pub fn pool_for_zone(zone: &str) -> &'static str {
    let zone = zone.trim();
    if zone.starts_with("Europe/") || zone.starts_with("Atlantic/") || zone == "GB" || zone == "WET" {
        "europe.pool.ntp.org"
    } else if zone.starts_with("America/Argentina")
        || zone.starts_with("America/Sao_Paulo")
        || zone.starts_with("America/Santiago")
        || zone.starts_with("America/Bogota")
        || zone.starts_with("America/Lima")
    {
        "south-america.pool.ntp.org"
    } else if zone.starts_with("America/") {
        "north-america.pool.ntp.org"
    } else if zone.starts_with("Asia/") || zone.starts_with("Indian/") {
        "asia.pool.ntp.org"
    } else if zone.starts_with("Australia/") || zone.starts_with("Pacific/") {
        "oceania.pool.ntp.org"
    } else if zone.starts_with("Africa/") {
        "africa.pool.ntp.org"
    } else {
        "pool.ntp.org"
    }
}

fn query_host(host: &str) -> Result<f64, String> {
    let addrs = (host, 123u16)
        .to_socket_addrs()
        .map_err(|e| format!("could not look up the name ({e})"))?
        .filter(|addr| addr.is_ipv4())
        .collect::<Vec<_>>();
    if addrs.is_empty() {
        return Err("no IPv4 address".into());
    }
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("could not open a socket ({e})"))?;
    sock.set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    let mut last = String::from("no reply");
    for addr in addrs.into_iter().take(2) {
        match once(&sock, addr) {
            Ok(offset) => return Ok(offset),
            Err(err) => last = err,
        }
    }
    Err(last)
}

fn once(sock: &UdpSocket, addr: std::net::SocketAddr) -> Result<f64, String> {
    let mut packet = [0u8; 48];
    packet[0] = 0x23; // version 4, client
    let t1 = unix_now()?;
    write_ntp(&mut packet[40..48], t1);
    sock.send_to(&packet, addr).map_err(|e| format!("send failed ({e})"))?;
    let mut buf = [0u8; 48];
    let (n, _) = sock.recv_from(&mut buf).map_err(|e| format!("no reply ({e})"))?;
    if n < 48 {
        return Err("short reply".into());
    }
    let t4 = unix_now()?;
    let t2 = read_ntp(&buf[32..40])?;
    let t3 = read_ntp(&buf[40..48])?;
    let offset = offset_secs(t1, t2, t3, t4);
    if !offset.is_finite() || offset.abs() > MAX_STEP_SECS {
        return Err("the reply was too far from this clock to trust".into());
    }
    Ok(offset)
}

pub fn offset_secs(t1: f64, t2: f64, t3: f64, t4: f64) -> f64 {
    ((t2 - t1) + (t3 - t4)) / 2.0
}

fn unix_now() -> Result<f64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .map_err(|_| "this clock is set before 1970".into())
}

fn write_ntp(dst: &mut [u8], unix_secs: f64) {
    let ntp = unix_secs + NTP_UNIX_DELTA;
    let secs = ntp.floor().max(0.0) as u32;
    let frac = ((ntp - secs as f64) * (u32::MAX as f64)).round() as u32;
    dst[..4].copy_from_slice(&secs.to_be_bytes());
    dst[4..8].copy_from_slice(&frac.to_be_bytes());
}

fn read_ntp(src: &[u8]) -> Result<f64, String> {
    if src.len() < 8 {
        return Err("short timestamp".into());
    }
    let secs = u32::from_be_bytes(src[0..4].try_into().unwrap()) as f64;
    let frac = u32::from_be_bytes(src[4..8].try_into().unwrap()) as f64 / (u32::MAX as f64);
    if secs <= NTP_UNIX_DELTA {
        return Err("server time was not usable".into());
    }
    Ok(secs + frac - NTP_UNIX_DELTA)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_matches_the_ntp_formula() {
        let off = offset_secs(100.0, 101.0, 101.2, 100.4);
        assert!((off - 0.9).abs() < 1e-9);
    }

    #[test]
    fn pools_follow_the_region() {
        assert_eq!(pool_for_zone("Europe/London"), "europe.pool.ntp.org");
        assert_eq!(pool_for_zone("America/New_York"), "north-america.pool.ntp.org");
        assert_eq!(pool_for_zone("America/Sao_Paulo"), "south-america.pool.ntp.org");
        assert_eq!(pool_for_zone("Asia/Tokyo"), "asia.pool.ntp.org");
        assert_eq!(pool_for_zone("Australia/Sydney"), "oceania.pool.ntp.org");
        assert_eq!(pool_for_zone("UTC"), "pool.ntp.org");
    }
}
