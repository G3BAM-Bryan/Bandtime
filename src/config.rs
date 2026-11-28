use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShareTarget {
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub port: u16,
    pub bind: String,
    pub multicast: String,
    pub per_station: usize,
    pub max_age_secs: u64,
    pub trim_outliers: bool,
    pub sigma: f64,
    pub smoothing: f64,
    pub exclude_low_confidence: bool,
    pub exclude_off_air: bool,
    pub cq_only: bool,
    /// Repeat every WS message to other programs, and pass their answers back.
    #[serde(default)]
    pub share: bool,
    #[serde(default)]
    pub shares: Vec<ShareTarget>,
    /// Step the clock on a timer, or when the average drifts past the band.
    #[serde(default)]
    pub auto_correct: bool,
    /// `30s`, `60s`, `5m`, `10m`, or `drift`.
    #[serde(default)]
    pub auto_mode: String,
    /// On open: turn OS time sync off and set the clock from an atomic server.
    #[serde(default = "yes")]
    pub atomic_on_start: bool,
    /// On close: turn OS time sync back on.
    #[serde(default = "yes")]
    pub restore_ntp_on_exit: bool,
    /// IANA time zone, such as Europe/London. Empty until the first run fills it in.
    #[serde(default)]
    pub timezone: String,
    /// `system`, `bandtime`, `wsjtx`, `night`, `paper`, or `contrast`.
    #[serde(default = "default_scheme")]
    pub scheme: String,
    /// Keep the average DT inside this many milliseconds. 100 or 50.
    #[serde(default = "default_hold")]
    pub hold_ms: u16,
    /// Step the clock when the average leaves the band.
    #[serde(default = "yes")]
    pub hold_enabled: bool,
}

fn yes() -> bool {
    true
}

fn default_hold() -> u16 {
    100
}

fn default_scheme() -> String {
    "bandtime".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 2237,
            bind: "0.0.0.0".into(),
            multicast: String::new(),
            per_station: 4,
            max_age_secs: 8 * 60,
            trim_outliers: true,
            sigma: 3.0,
            smoothing: 1.0,
            exclude_low_confidence: true,
            exclude_off_air: true,
            cq_only: false,
            share: false,
            shares: Vec::new(),
            auto_correct: false,
            auto_mode: "60s".into(),
            atomic_on_start: true,
            restore_ntp_on_exit: true,
            timezone: String::new(),
            scheme: default_scheme(),
            hold_ms: 100,
            hold_enabled: true,
        }
    }
}

impl Config {
    pub fn hold_secs(&self) -> f64 {
        let ms = if self.hold_ms == 50 { 50 } else { 100 };
        ms as f64 / 1000.0
    }

    pub fn hold_label(&self) -> &'static str {
        if self.hold_ms == 50 { "±50 ms" } else { "±100 ms" }
    }
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("bandtime").join("config.toml")
}

pub fn load() -> Config {
    let path = config_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return Config::default();
    };
    toml::from_str(&text).unwrap_or_else(|_| Config::default())
}

pub fn save(config: &Config) {
    let path = config_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(text) = toml::to_string_pretty(config) {
        let _ = fs::write(path, text);
    }
}
