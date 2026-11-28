//! WSJT-X UDP datagrams (QDataStream, big-endian).
//!
//! Header: magic `0xadbccbda`, schema `u32`, then a message.
//! Strings are a `u32` byte length (or `0xffffffff` for null) followed by UTF-8.
//! `DT` is a Qt float written as an IEEE-754 double. `QTime` is milliseconds
//! since midnight. See WSJT-X `Network/NetworkMessage.hpp`.

use std::fmt;

pub const MAGIC: u32 = 0xadbccbda;
pub const MSG_HEARTBEAT: u32 = 0;
pub const MSG_STATUS: u32 = 1;
pub const MSG_DECODE: u32 = 2;
pub const MSG_CLEAR: u32 = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum ProtoError {
    Truncated,
    Magic(u32),
    Schema(u32),
    TooLong,
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Truncated => write!(f, "truncated datagram"),
            ProtoError::Magic(m) => write!(f, "bad magic {m:#x}"),
            ProtoError::Schema(s) => write!(f, "unsupported schema {s}"),
            ProtoError::TooLong => write!(f, "string length is unreasonable"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decode {
    pub id: String,
    pub new: bool,
    pub time_ms: u32,
    pub snr: i32,
    pub dt: f64,
    pub delta_freq: u32,
    pub mode: String,
    pub message: String,
    pub low_confidence: bool,
    pub off_air: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Heartbeat {
        id: String,
        max_schema: Option<u32>,
        version: String,
        revision: String,
    },
    Status {
        id: String,
        dial_hz: u64,
        mode: String,
        de_call: String,
        decoding: bool,
        transmitting: bool,
    },
    Decode(Decode),
    Clear { id: String },
    Other { type_id: u32 },
}

struct Reader<'a> {
    buf: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, i: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], ProtoError> {
        let end = self.i.checked_add(n).ok_or(ProtoError::Truncated)?;
        if end > self.buf.len() {
            return Err(ProtoError::Truncated);
        }
        let slice = &self.buf[self.i..end];
        self.i = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, ProtoError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, ProtoError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32, ProtoError> {
        Ok(self.u32()? as i32)
    }

    fn u64(&mut self) -> Result<u64, ProtoError> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes(b.try_into().unwrap()))
    }

    fn f64(&mut self) -> Result<f64, ProtoError> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes(b.try_into().unwrap()))
    }

    fn bool(&mut self) -> Result<bool, ProtoError> {
        Ok(self.u8()? != 0)
    }

    fn bytes(&mut self) -> Result<Vec<u8>, ProtoError> {
        let len = self.u32()?;
        if len == 0xffff_ffff {
            return Ok(Vec::new());
        }
        if len > 1_000_000 {
            return Err(ProtoError::TooLong);
        }
        Ok(self.take(len as usize)?.to_vec())
    }

    fn str(&mut self) -> Result<String, ProtoError> {
        Ok(String::from_utf8_lossy(&self.bytes()?).into_owned())
    }
}

pub fn parse(datagram: &[u8]) -> Result<Message, ProtoError> {
    let mut r = Reader::new(datagram);
    let magic = r.u32()?;
    if magic != MAGIC {
        return Err(ProtoError::Magic(magic));
    }
    let schema = r.u32()?;
    if schema == 0 || schema > 16 {
        return Err(ProtoError::Schema(schema));
    }
    let kind = r.u32()?;
    match kind {
        MSG_HEARTBEAT => Ok(Message::Heartbeat {
            id: r.str()?,
            max_schema: r.u32().ok(),
            version: r.str().unwrap_or_default(),
            revision: r.str().unwrap_or_default(),
        }),
        MSG_STATUS => parse_status(&mut r),
        MSG_DECODE => Ok(Message::Decode(parse_decode(&mut r)?)),
        MSG_CLEAR => Ok(Message::Clear { id: r.str()? }),
        other => Ok(Message::Other { type_id: other }),
    }
}

fn parse_status(r: &mut Reader<'_>) -> Result<Message, ProtoError> {
    let id = r.str()?;
    let dial_hz = r.u64()?;
    let mode = r.str()?;
    let _dx_call = r.str()?;
    let _report = r.str()?;
    let _tx_mode = r.str()?;
    let _tx_enabled = r.bool()?;
    let transmitting = r.bool()?;
    let decoding = r.bool()?;
    let _rx_df = r.u32().unwrap_or(0);
    let _tx_df = r.u32().unwrap_or(0);
    let de_call = r.str().unwrap_or_default();
    Ok(Message::Status {
        id,
        dial_hz,
        mode,
        de_call,
        decoding,
        transmitting,
    })
}

fn parse_decode(r: &mut Reader<'_>) -> Result<Decode, ProtoError> {
    Ok(Decode {
        id: r.str()?,
        new: r.bool()?,
        time_ms: r.u32()?,
        snr: r.i32()?,
        dt: r.f64()?,
        delta_freq: r.u32()?,
        mode: r.str()?,
        message: r.str()?,
        low_confidence: r.bool().unwrap_or(false),
        off_air: r.bool().unwrap_or(false),
    })
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_f64(buf: &mut Vec<u8>, v: f64) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_str(buf: &mut Vec<u8>, s: &str) {
    push_u32(buf, s.len() as u32);
    buf.extend_from_slice(s.as_bytes());
}

/// Heartbeat reply so WSJT-X keeps the negotiated schema.
pub fn encode_heartbeat(schema: u32, id: &str, version: &str) -> Vec<u8> {
    let mut b = Vec::with_capacity(64);
    push_u32(&mut b, MAGIC);
    push_u32(&mut b, schema.clamp(2, 3));
    push_u32(&mut b, MSG_HEARTBEAT);
    push_str(&mut b, id);
    push_u32(&mut b, 3);
    push_str(&mut b, version);
    push_str(&mut b, "");
    b
}

pub fn encode_decode(d: &Decode) -> Vec<u8> {
    let mut b = Vec::with_capacity(128);
    push_u32(&mut b, MAGIC);
    push_u32(&mut b, 3);
    push_u32(&mut b, MSG_DECODE);
    push_str(&mut b, &d.id);
    b.push(u8::from(d.new));
    push_u32(&mut b, d.time_ms);
    push_u32(&mut b, d.snr as u32);
    push_f64(&mut b, d.dt);
    push_u32(&mut b, d.delta_freq);
    push_str(&mut b, &d.mode);
    push_str(&mut b, &d.message);
    b.push(u8::from(d.low_confidence));
    b.push(u8::from(d.off_air));
    b
}

pub fn encode_clear(id: &str) -> Vec<u8> {
    let mut b = Vec::new();
    push_u32(&mut b, MAGIC);
    push_u32(&mut b, 3);
    push_u32(&mut b, MSG_CLEAR);
    push_str(&mut b, id);
    b
}

pub fn encode_status_min(dial_hz: u64, mode: &str, de_call: &str) -> Vec<u8> {
    let mut b = Vec::new();
    push_u32(&mut b, MAGIC);
    push_u32(&mut b, 3);
    push_u32(&mut b, MSG_STATUS);
    push_str(&mut b, "WSJT-X");
    push_u64(&mut b, dial_hz);
    push_str(&mut b, mode);
    push_str(&mut b, "");
    push_str(&mut b, "");
    push_str(&mut b, mode);
    b.push(0); // tx enabled
    b.push(0); // transmitting
    b.push(0); // decoding
    push_u32(&mut b, 1500);
    push_u32(&mut b, 1500);
    push_str(&mut b, de_call);
    b
}

pub fn fmt_clock(ms: u32) -> String {
    if ms == u32::MAX {
        return "--:--:--".to_string();
    }
    let total = (ms / 1000) % 86_400;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn fmt_mhz(hz: u64) -> String {
    if hz == 0 {
        return "—".to_string();
    }
    format!("{:.3}", hz as f64 / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Decode {
        Decode {
            id: "WSJT-X".into(),
            new: true,
            time_ms: 3 * 3_600_000 + 34 * 60_000 + 30_000,
            snr: -16,
            dt: 0.1,
            delta_freq: 2590,
            mode: "FT8".into(),
            message: "CQ HI AC3BS FN10".into(),
            low_confidence: false,
            off_air: false,
        }
    }

    #[test]
    fn roundtrip_decode_matches_screenshot_shape() {
        let d = sample();
        let msg = parse(&encode_decode(&d)).unwrap();
        match msg {
            Message::Decode(got) => {
                assert_eq!(got, d);
                assert_eq!(fmt_clock(got.time_ms), "03:34:30");
                assert!((got.dt - 0.1).abs() < 1e-12);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn ignores_unknown_message_type() {
        let mut b = Vec::new();
        b.extend_from_slice(&MAGIC.to_be_bytes());
        b.extend_from_slice(&3u32.to_be_bytes());
        b.extend_from_slice(&99u32.to_be_bytes());
        match parse(&b).unwrap() {
            Message::Other { type_id } => assert_eq!(type_id, 99),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(matches!(parse(&[0, 1, 2, 3, 0, 0, 0, 2]), Err(ProtoError::Magic(_))));
    }

    #[test]
    fn heartbeat_roundtrip_and_clear() {
        let bytes = encode_heartbeat(3, "BandTime", "1.0.0");
        match parse(&bytes).unwrap() {
            Message::Heartbeat { id, max_schema, version, .. } => {
                assert_eq!(id, "BandTime");
                assert_eq!(max_schema, Some(3));
                assert_eq!(version, "1.0.0");
            }
            other => panic!("{other:?}"),
        }
        match parse(&encode_clear("WSJT-X")).unwrap() {
            Message::Clear { id } => assert_eq!(id, "WSJT-X"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn status_reads_dial_and_mode() {
        let bytes = encode_status_min(14_074_000, "FT8", "K1ABC");
        match parse(&bytes).unwrap() {
            Message::Status { dial_hz, mode, de_call, .. } => {
                assert_eq!(dial_hz, 14_074_000);
                assert_eq!(mode, "FT8");
                assert_eq!(de_call, "K1ABC");
                assert_eq!(fmt_mhz(dial_hz), "14.074");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn null_string_and_trailing_bytes() {
        let mut bytes = encode_decode(&sample());
        bytes.extend_from_slice(&[1, 2, 3, 4]);
        assert!(parse(&bytes).is_ok());
    }
}
