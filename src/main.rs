//! BandTime window: WSJT-X decodes, the average DT, and a clock step.

use bandtime::clock::{self, MAX_STEP_SECS};
use bandtime::config::{self, Config};
use bandtime::listener::{self, Listener, NetEvent};
use bandtime::meter;
use bandtime::protocol::{self, Decode};
use bandtime::stats::{self, Estimate, Sample, StatsOpts};
use iced::widget::{
    button, checkbox, column, container, image, pick_list, responsive, row, scrollable, slider, text,
    text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

const SANS: Font = Font::with_name("Liberation Sans");
const MONO: Font = Font::with_name("Liberation Mono");

fn sans_bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..SANS
    }
}

use std::cell::Cell;

#[derive(Clone, Copy)]
struct Paint {
    bg: Color,
    surface: Color,
    surface_2: Color,
    fg: Color,
    muted: Color,
    line: Color,
    accent: Color,
    accent_ink: Color,
    accent_hover: Color,
    accent_press: Color,
    amber: Color,
    select: Color,
    ghost_hover: Color,
}

thread_local! {
    static PAINT: Cell<Paint> = Cell::new(Paint {
        bg: Color::BLACK,
        surface: Color::BLACK,
        surface_2: Color::BLACK,
        fg: Color::WHITE,
        muted: Color::WHITE,
        line: Color::WHITE,
        accent: Color::WHITE,
        accent_ink: Color::BLACK,
        accent_hover: Color::WHITE,
        accent_press: Color::WHITE,
        amber: Color::WHITE,
        select: Color::BLACK,
        ghost_hover: Color::BLACK,
    });
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

fn paint() -> Paint {
    PAINT.with(|cell| cell.get())
}

fn set_paint(paint: Paint) {
    PAINT.with(|cell| cell.set(paint));
}

fn scheme_paint(id: &str) -> Paint {
    match id {
        "system" => {
            if desktop_is_dark() {
                breeze_dark()
            } else {
                breeze_light()
            }
        }
        "wsjtx" => wsjtx(),
        "night" => night_desk(),
        "paper" => paper(),
        "contrast" => high_contrast(),
        _ => bandtime_paint(),
    }
}

fn bandtime_paint() -> Paint {
    Paint {
        bg: rgb(0x10, 0x13, 0x0e),
        surface: rgb(0x19, 0x1e, 0x14),
        surface_2: rgb(0x23, 0x2a, 0x1b),
        fg: rgb(0xe7, 0xee, 0xdc),
        muted: rgb(0x9a, 0xa5, 0x8c),
        line: rgb(0x31, 0x38, 0x28),
        accent: rgb(0xd6, 0xf1, 0x5a),
        accent_ink: rgb(0x1a, 0x22, 0x08),
        accent_hover: rgb(0xe7, 0xff, 0x86),
        accent_press: rgb(0xb5, 0xd2, 0x3c),
        amber: rgb(0xf0, 0xc1, 0x4a),
        select: rgb(0x2c, 0x3a, 0x18),
        ghost_hover: rgb(0x2e, 0x36, 0x24),
    }
}

fn breeze_light() -> Paint {
    Paint {
        bg: rgb(0xef, 0xf0, 0xf1),
        surface: rgb(0xfc, 0xfc, 0xfc),
        surface_2: rgb(0xe6, 0xe8, 0xea),
        fg: rgb(0x23, 0x26, 0x27),
        muted: rgb(0x5c, 0x63, 0x66),
        line: rgb(0xc4, 0xc9, 0xcd),
        accent: rgb(0x3d, 0xae, 0xe9),
        accent_ink: rgb(0xff, 0xff, 0xff),
        accent_hover: rgb(0x5d, 0xc0, 0xf0),
        accent_press: rgb(0x1d, 0x99, 0xd6),
        amber: rgb(0xc0, 0x6a, 0x00),
        select: rgb(0xd4, 0xec, 0xf8),
        ghost_hover: rgb(0xdd, 0xe1, 0xe4),
    }
}

fn breeze_dark() -> Paint {
    Paint {
        bg: rgb(0x1b, 0x1e, 0x20),
        surface: rgb(0x23, 0x27, 0x2b),
        surface_2: rgb(0x31, 0x36, 0x3b),
        fg: rgb(0xef, 0xf0, 0xf1),
        muted: rgb(0x9c, 0xa3, 0xa7),
        line: rgb(0x3d, 0x45, 0x4b),
        accent: rgb(0x3d, 0xae, 0xe9),
        accent_ink: rgb(0x0b, 0x1c, 0x24),
        accent_hover: rgb(0x5d, 0xc0, 0xf0),
        accent_press: rgb(0x1d, 0x99, 0xd6),
        amber: rgb(0xf0, 0xb4, 0x29),
        select: rgb(0x1c, 0x3c, 0x4c),
        ghost_hover: rgb(0x3b, 0x42, 0x48),
    }
}

fn wsjtx() -> Paint {
    Paint {
        bg: rgb(0xe6, 0xe6, 0xe6),
        surface: rgb(0xf7, 0xf7, 0xf7),
        surface_2: rgb(0xeb, 0xeb, 0xeb),
        fg: rgb(0x1a, 0x1a, 0x1a),
        muted: rgb(0x55, 0x55, 0x55),
        line: rgb(0xc4, 0xc4, 0xc4),
        accent: rgb(0x2f, 0x6f, 0xad),
        accent_ink: rgb(0xff, 0xff, 0xff),
        accent_hover: rgb(0x3d, 0x82, 0xc4),
        accent_press: rgb(0x24, 0x5a, 0x8c),
        amber: rgb(0xa1, 0x5c, 0x00),
        select: rgb(0xd6, 0xe6, 0xf5),
        ghost_hover: rgb(0xde, 0xde, 0xde),
    }
}

fn night_desk() -> Paint {
    Paint {
        bg: rgb(0x12, 0x14, 0x1a),
        surface: rgb(0x1c, 0x20, 0x30),
        surface_2: rgb(0x26, 0x2b, 0x3d),
        fg: rgb(0xe6, 0xe8, 0xef),
        muted: rgb(0x93, 0x9a, 0xab),
        line: rgb(0x34, 0x3a, 0x4e),
        accent: rgb(0x7a, 0xa2, 0xf7),
        accent_ink: rgb(0x10, 0x13, 0x1c),
        accent_hover: rgb(0x9b, 0xb6, 0xff),
        accent_press: rgb(0x5b, 0x84, 0xe0),
        amber: rgb(0xe0, 0xaf, 0x68),
        select: rgb(0x28, 0x30, 0x44),
        ghost_hover: rgb(0x30, 0x36, 0x4a),
    }
}

fn paper() -> Paint {
    Paint {
        bg: rgb(0xf4, 0xf0, 0xe6),
        surface: rgb(0xff, 0xfd, 0xf8),
        surface_2: rgb(0xef, 0xe8, 0xd8),
        fg: rgb(0x2a, 0x26, 0x1c),
        muted: rgb(0x6e, 0x67, 0x58),
        line: rgb(0xdd, 0xd4, 0xc0),
        accent: rgb(0x2f, 0x7d, 0x4a),
        accent_ink: rgb(0xf4, 0xff, 0xf6),
        accent_hover: rgb(0x3d, 0x96, 0x60),
        accent_press: rgb(0x24, 0x63, 0x3b),
        amber: rgb(0xa1, 0x5c, 0x07),
        select: rgb(0xe5, 0xf2, 0xe8),
        ghost_hover: rgb(0xe6, 0xdf, 0xcf),
    }
}

fn high_contrast() -> Paint {
    Paint {
        bg: rgb(0x00, 0x00, 0x00),
        surface: rgb(0x0a, 0x0a, 0x0a),
        surface_2: rgb(0x16, 0x16, 0x16),
        fg: rgb(0xff, 0xff, 0xff),
        muted: rgb(0xc8, 0xc8, 0xc8),
        line: rgb(0xff, 0xff, 0xff),
        accent: rgb(0xff, 0xe1, 0x4a),
        accent_ink: rgb(0x00, 0x00, 0x00),
        accent_hover: rgb(0xff, 0xf1, 0xa0),
        accent_press: rgb(0xe0, 0xc0, 0x20),
        amber: rgb(0xff, 0x9f, 0x1c),
        select: rgb(0x2a, 0x2a, 0x00),
        ghost_hover: rgb(0x22, 0x22, 0x22),
    }
}

fn desktop_is_dark() -> bool {
    use std::sync::Mutex;
    static CACHE: Mutex<(u64, bool)> = Mutex::new((u64::MAX, false));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.0 == now {
        return cache.1;
    }
    let dark = detect_desktop_dark();
    *cache = (now, dark);
    dark
}

fn detect_desktop_dark() -> bool {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    if let Some(home) = &home {
        if let Ok(text) = std::fs::read_to_string(home.join(".config/kdeglobals")) {
            for line in text.lines() {
                let line = line.trim();
                if let Some(value) = line.strip_prefix("ColorScheme=") {
                    let value = value.to_ascii_lowercase();
                    if value.contains("dark") {
                        return true;
                    }
                    if !value.is_empty() {
                        return false;
                    }
                }
            }
        }
        for rel in [".config/gtk-3.0/settings.ini", ".config/gtk-4.0/settings.ini"] {
            if let Ok(text) = std::fs::read_to_string(home.join(rel)) {
                let text = text.to_ascii_lowercase();
                if text.contains("prefer-dark-theme=1") || text.contains("prefer-dark") {
                    return true;
                }
            }
        }
    }
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("prefer-dark") {
            return true;
        }
        if text.contains("prefer-light") || text.contains("default") {
            return false;
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoMode {
    Sec30,
    Sec60,
    Min5,
    Min10,
    Drift,
}

impl AutoMode {
    const ALL: [AutoMode; 5] = [
        AutoMode::Sec30,
        AutoMode::Sec60,
        AutoMode::Min5,
        AutoMode::Min10,
        AutoMode::Drift,
    ];

    fn parse(raw: &str) -> Self {
        match raw {
            "30s" => Self::Sec30,
            "5m" => Self::Min5,
            "10m" => Self::Min10,
            "drift" => Self::Drift,
            _ => Self::Sec60,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Sec30 => "30s",
            Self::Sec60 => "60s",
            Self::Min5 => "5m",
            Self::Min10 => "10m",
            Self::Drift => "drift",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Sec30 => "Every 30 s",
            Self::Sec60 => "Every 60 s",
            Self::Min5 => "Every 5 min",
            Self::Min10 => "Every 10 min",
            Self::Drift => "When the average leaves the band",
        }
    }

    fn wait_ms(self) -> u64 {
        match self {
            Self::Sec30 => 30_000,
            Self::Sec60 => 60_000,
            Self::Min5 => 5 * 60_000,
            Self::Min10 => 10 * 60_000,
            Self::Drift => 20_000,
        }
    }
}

impl std::fmt::Display for AutoMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldChoice {
    Ms100,
    Ms50,
}

impl HoldChoice {
    fn from_ms(ms: u16) -> Self {
        if ms == 50 { Self::Ms50 } else { Self::Ms100 }
    }

    fn ms(self) -> u16 {
        match self {
            Self::Ms100 => 100,
            Self::Ms50 => 50,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ms100 => "±100 ms",
            Self::Ms50 => "±50 ms",
        }
    }
}

impl std::fmt::Display for HoldChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

const ZONES: &[&str] = &[
    "Europe/London",
    "Europe/Dublin",
    "Europe/Lisbon",
    "Europe/Paris",
    "Europe/Brussels",
    "Europe/Amsterdam",
    "Europe/Berlin",
    "Europe/Madrid",
    "Europe/Rome",
    "Europe/Zurich",
    "Europe/Stockholm",
    "Europe/Oslo",
    "Europe/Copenhagen",
    "Europe/Helsinki",
    "Europe/Athens",
    "Europe/Warsaw",
    "Europe/Prague",
    "Europe/Vienna",
    "Europe/Bucharest",
    "Europe/Moscow",
    "Atlantic/Reykjavik",
    "America/New_York",
    "America/Toronto",
    "America/Chicago",
    "America/Denver",
    "America/Los_Angeles",
    "America/Vancouver",
    "America/Sao_Paulo",
    "America/Argentina/Buenos_Aires",
    "Pacific/Honolulu",
    "Asia/Dubai",
    "Asia/Kolkata",
    "Asia/Singapore",
    "Asia/Hong_Kong",
    "Asia/Shanghai",
    "Asia/Tokyo",
    "Australia/Perth",
    "Australia/Sydney",
    "Pacific/Auckland",
    "UTC",
];

fn zone_list(current: &str) -> Vec<String> {
    let mut zones: Vec<String> = ZONES.iter().map(|z| (*z).to_string()).collect();
    if !current.is_empty() && !zones.iter().any(|z| z == current) {
        zones.insert(0, current.to_string());
    }
    zones
}

fn main() -> iced::Result {
    let icon = iced::window::icon::from_file_data(
        include_bytes!("../assets/bandtime-256.png"),
        None,
    )
    .ok();
    let mut window = iced::window::Settings::default();
    window.size = iced::Size::new(1120.0, 860.0);
    window.min_size = Some(iced::Size::new(440.0, 480.0));
    window.icon = icon;
    #[cfg(target_os = "linux")]
    {
        window.platform_specific.application_id = "bandtime".to_string();
    }

    iced::application(State::new, State::update, State::view)
        .title(State::title)
        .subscription(State::subscription)
        .theme(State::theme)
        .window(window)
        .exit_on_close_request(false)
        .font(include_bytes!("../assets/LiberationSans-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/LiberationSans-Bold.ttf").as_slice())
        .font(include_bytes!("../assets/LiberationMono-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/LiberationMono-Bold.ttf").as_slice())
        .default_font(SANS)
        .centered()
        .run()
}

struct Row {
    id: u64,
    decode: Decode,
    station: String,
    cq: bool,
    at_ms: u64,
}

struct Pending {
    delta: f64,
    reason: String,
}

struct Done {
    text: String,
    delta: Option<f64>,
}

struct ShareDraft {
    name: String,
    host: String,
    port_text: String,
}

struct State {
    config: Config,
    port_text: String,
    bind_text: String,
    multi_text: String,
    drafts: Vec<ShareDraft>,
    rows: VecDeque<Row>,
    next_id: u64,
    selected: Option<u64>,
    link: String,
    link_ok: bool,
    client: String,
    radio: String,
    decode_count: u64,
    ntp: Option<bool>,
    tick: u32,
    busy: bool,
    last_auto_ms: u64,
    last_hold_ms: u64,
    notice: String,
    log: VecDeque<String>,
    events: Receiver<NetEvent>,
    tx: Sender<NetEvent>,
    listener: Option<Listener>,
    relay: listener::Relay,
    adjust_rx: Option<Receiver<Result<Done, String>>>,
    show_settings: bool,
    zones: Vec<String>,
    zone_text: String,
    meter_key: Option<(i32, i32, bool)>,
    meter: Option<iced::widget::image::Handle>,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    PortChanged(String),
    BindChanged(String),
    MultiChanged(String),
    Listen,
    ShareToggle(bool),
    ShareName(usize, String),
    ShareHost(usize, String),
    SharePort(usize, String),
    ShareAdd,
    ShareRemove(usize),
    Select(u64),
    SyncSelected,
    ApplyAverage,
    Nudge(i32),
    ClearDecodes,
    CqOnly(bool),
    Trim(bool),
    ExcludeLow(bool),
    Smoothing(f32),
    Age(f32),
    PerStation(f32),
    AutoToggle(bool),
    AutoMode(AutoMode),
    ToggleSettings,
    Zone(String),
    ZoneTyped(String),
    ZoneApply,
    AtomicOnStart(bool),
    RestoreNtp(bool),
    HoldToggle(bool),
    HoldPicked(HoldChoice),
    Scheme(&'static str),
    AtomicNow,
    Shutdown,
}

impl State {
    fn new() -> Self {
        let mut config = config::load();
        if config.timezone.is_empty() {
            config.timezone = clock::system_timezone();
        }
        if config.hold_ms != 50 && config.hold_ms != 100 {
            config.hold_ms = 100;
        }
        let zones = zone_list(&config.timezone);
        let zone_text = config.timezone.clone();
        let (tx, events) = mpsc::channel();
        let drafts = config
            .shares
            .iter()
            .map(|s| ShareDraft {
                name: s.name.clone(),
                host: s.host.clone(),
                port_text: s.port.to_string(),
            })
            .collect();
        let mut state = Self {
            port_text: config.port.to_string(),
            bind_text: config.bind.clone(),
            multi_text: config.multicast.clone(),
            drafts,
            rows: VecDeque::new(),
            next_id: 1,
            selected: None,
            link: "Starting…".into(),
            link_ok: false,
            client: String::new(),
            radio: String::new(),
            decode_count: 0,
            ntp: clock::ntp_enabled(),
            tick: 0,
            busy: false,
            last_auto_ms: now_ms(),
            last_hold_ms: now_ms(),
            notice: String::new(),
            log: VecDeque::new(),
            events,
            tx,
            listener: None,
            relay: listener::Relay::new(),
            adjust_rx: None,
            show_settings: false,
            zones,
            zone_text,
            meter_key: None,
            meter: None,
            config,
        };
        state.start_listener();
        state.refresh_meter();
        if state.config.atomic_on_start {
            state.launch_atomic();
        }
        state
    }

    fn title(&self) -> String {
        "BandTime".into()
    }

    fn theme(&self) -> Theme {
        let p = scheme_paint(&self.config.scheme);
        set_paint(p);
        Theme::custom(
            "BandTime".to_string(),
            iced::theme::Palette {
                background: p.bg,
                text: p.fg,
                primary: p.accent,
                success: p.accent,
                danger: p.amber,
                warning: p.amber,
            },
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(std::time::Duration::from_millis(150)).map(|_| Message::Tick),
            iced::window::close_requests().map(|_| Message::Shutdown),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.drain();
                self.tick = self.tick.wrapping_add(1);
                if self.tick % 40 == 0 {
                    self.ntp = clock::ntp_enabled();
                }
                if let Some(rx) = &self.adjust_rx {
                    if let Ok(result) = rx.try_recv() {
                        self.busy = false;
                        self.adjust_rx = None;
                        match result {
                            Ok(done) => {
                                if let Some(delta) = done.delta {
                                    if delta.abs() > 1.0 {
                                        self.rows.clear();
                                        self.selected = None;
                                    } else {
                                        self.shift_rows(delta);
                                    }
                                }
                                self.push_log(done.text);
                                self.ntp = clock::ntp_enabled();
                            }
                            Err(err) => self.push_log(err),
                        }
                        self.refresh_meter();
                    }
                }
                self.maybe_auto();
                self.refresh_meter();
            }
            Message::PortChanged(v) => {
                if v.len() <= 5 && v.chars().all(|c| c.is_ascii_digit()) {
                    self.port_text = v;
                }
            }
            Message::BindChanged(v) => self.bind_text = v,
            Message::MultiChanged(v) => self.multi_text = v,
            Message::Listen => {
                self.config.bind = self.bind_text.trim().to_string();
                self.config.multicast = self.multi_text.trim().to_string();
                self.config.shares = self.valid_shares();
                if let Ok(port) = self.port_text.parse::<u16>() {
                    if port > 0 {
                        self.config.port = port;
                        config::save(&self.config);
                        self.start_listener();
                    }
                }
            }
            Message::ShareToggle(on) => {
                self.config.share = on;
                if on && self.drafts.is_empty() {
                    self.drafts.push(self.fresh_program(true));
                }
                self.commit_shares();
            }
            Message::ShareName(i, v) => {
                if let Some(row) = self.drafts.get_mut(i) {
                    if v.chars().count() <= 48 {
                        row.name = v;
                    }
                }
                self.commit_shares();
            }
            Message::ShareHost(i, v) => {
                if let Some(row) = self.drafts.get_mut(i) {
                    if v.len() <= 64 && v.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
                        row.host = v;
                    }
                }
                self.commit_shares();
            }
            Message::SharePort(i, v) => {
                if let Some(row) = self.drafts.get_mut(i) {
                    if v.len() <= 5 && v.chars().all(|c| c.is_ascii_digit()) {
                        row.port_text = v;
                    }
                }
                self.commit_shares();
            }
            Message::ShareAdd => {
                if self.drafts.len() < 32 {
                    let first = self.drafts.is_empty();
                    self.drafts.push(self.fresh_program(first));
                    self.config.share = true;
                    self.commit_shares();
                }
            }
            Message::ShareRemove(i) => {
                if i < self.drafts.len() {
                    self.drafts.remove(i);
                    self.commit_shares();
                }
            }
            Message::Select(id) => self.selected = Some(id),
            Message::SyncSelected => {
                if let Some(row) = self.selected_row() {
                    let delta = -row.decode.dt;
                    let reason = format!(
                        "{}  DT {:+.3} s",
                        row.station,
                        row.decode.dt
                    );
                    self.ask(delta, reason);
                }
            }
            Message::ApplyAverage => {
                let est = self.estimate();
                if est.count == 0 {
                    return Task::none();
                }
                let shown = est.shown(self.config.trim_outliers);
                let delta = stats::correction_secs(shown, self.config.smoothing);
                let reason = format!(
                    "band average {:+.3} s × {:.0}%",
                    shown,
                    self.config.smoothing * 100.0
                );
                self.ask(delta, reason);
            }
            Message::Nudge(ms) => {
                let delta = ms as f64 / 1000.0;
                self.ask(delta, format!("manual nudge {ms:+} ms"));
            }
            Message::ClearDecodes => {
                self.rows.clear();
                self.selected = None;
            }
            Message::CqOnly(v) => {
                self.config.cq_only = v;
                config::save(&self.config);
            }
            Message::Trim(v) => {
                self.config.trim_outliers = v;
                config::save(&self.config);
            }
            Message::ExcludeLow(v) => {
                self.config.exclude_low_confidence = v;
                config::save(&self.config);
            }
            Message::Smoothing(v) => {
                self.config.smoothing = v as f64;
                config::save(&self.config);
            }
            Message::Age(v) => {
                self.config.max_age_secs = (v as u64).max(1) * 60;
                config::save(&self.config);
            }
            Message::PerStation(v) => {
                self.config.per_station = v.round() as usize;
                config::save(&self.config);
            }
            Message::AutoToggle(on) => {
                self.config.auto_correct = on;
                self.last_auto_ms = now_ms();
                config::save(&self.config);
            }
            Message::AutoMode(mode) => {
                self.config.auto_mode = mode.key().into();
                self.last_auto_ms = now_ms();
                config::save(&self.config);
            }
            Message::ToggleSettings => self.show_settings = !self.show_settings,
            Message::Zone(zone) => self.apply_zone(zone),
            Message::ZoneTyped(v) => {
                if v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-')) {
                    self.zone_text = v;
                }
            }
            Message::ZoneApply => self.apply_zone(self.zone_text.trim().to_string()),
            Message::AtomicOnStart(on) => {
                self.config.atomic_on_start = on;
                config::save(&self.config);
            }
            Message::RestoreNtp(on) => {
                self.config.restore_ntp_on_exit = on;
                config::save(&self.config);
            }
            Message::HoldToggle(on) => {
                self.config.hold_enabled = on;
                self.last_hold_ms = now_ms();
                config::save(&self.config);
                self.refresh_meter();
            }
            Message::HoldPicked(choice) => {
                self.config.hold_ms = choice.ms();
                self.last_hold_ms = now_ms();
                config::save(&self.config);
                self.refresh_meter();
            }
            Message::Scheme(id) => {
                self.config.scheme = id.to_string();
                config::save(&self.config);
                set_paint(scheme_paint(id));
            }
            Message::AtomicNow => self.launch_atomic(),
            Message::Shutdown => {
                if self.config.restore_ntp_on_exit {
                    if let Err(err) = clock::set_ntp_with_auth(true) {
                        eprintln!("BandTime could not turn automatic time back on: {err}");
                    }
                }
                return iced::exit();
            }
        }
        Task::none()
    }

    fn ask(&mut self, delta: f64, reason: String) {
        if self.busy {
            return;
        }
        if !delta.is_finite() || delta.abs() > MAX_STEP_SECS {
            self.push_log(format!(
                "Not applied. {:+.0} ms is outside the ±{:.0} s safety limit.",
                delta * 1000.0,
                MAX_STEP_SECS
            ));
            return;
        }
        if delta.abs() < 0.000_5 {
            self.push_log("Already within half a millisecond. No step taken.".into());
            return;
        }
        self.launch_adjust(Pending { delta, reason });
    }

    fn launch_adjust(&mut self, pending: Pending) {
        self.busy = true;
        let (tx, rx) = mpsc::channel();
        let delta = pending.delta;
        let reason = pending.reason;
        std::thread::spawn(move || {
            // NTP is always turned off. Debian's time service would undo the step.
            let result = clock::apply_with_auth(delta, true)
                .map(|text| Done { text: format!("{text}  {reason}."), delta: Some(delta) });
            let _ = tx.send(result);
        });
        self.adjust_rx = Some(rx);
        self.notice.clear();
    }

    fn launch_atomic(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.push_log("Checking atomic time…".into());
        let zone = self.config.timezone.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| {
                let sample = bandtime::atomic::query(&zone)?;
                let text = clock::apply_atomic_step(sample.offset_secs, &zone, true)?;
                Ok(Done {
                    text: format!("{text}  {}", sample.server),
                    delta: Some(sample.offset_secs),
                })
            })();
            let _ = tx.send(result);
        });
        self.adjust_rx = Some(rx);
        self.notice.clear();
    }

    fn apply_zone(&mut self, zone: String) {
        let zone = zone.trim().to_string();
        if zone.is_empty() {
            return;
        }
        self.zone_text = zone.clone();
        self.config.timezone = zone.clone();
        self.zones = zone_list(&zone);
        config::save(&self.config);
        if self.busy {
            self.push_log(format!("Time zone saved as {zone}. It will be applied with the next atomic set."));
            return;
        }
        self.busy = true;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = clock::set_timezone_with_auth(&zone).map(|_| Done {
                text: format!("Location set to {zone}."),
                delta: None,
            });
            let _ = tx.send(result);
        });
        self.adjust_rx = Some(rx);
    }

    fn refresh_meter(&mut self) {
        let est = self.estimate();
        let dt_ms = if est.count == 0 {
            None
        } else {
            Some(est.shown(self.config.trim_outliers) * 1000.0)
        };
        let key_dt = dt_ms.map(|v| v.round() as i32).unwrap_or(i32::MIN);
        let key = (key_dt, self.config.hold_ms as i32, dt_ms.is_some());
        if self.meter_key == Some(key) {
            return;
        }
        let pixels = meter::draw(dt_ms.map(|v| v as f32), self.config.hold_ms as f32);
        self.meter = Some(iced::widget::image::Handle::from_rgba(meter::WIDTH, meter::HEIGHT, pixels));
        self.meter_key = Some(key);
    }

    fn shift_rows(&mut self, delta: f64) {
        for row in &mut self.rows {
            row.decode.dt += delta;
        }
    }

    fn maybe_auto(&mut self) {
        if self.busy {
            return;
        }
        let now = now_ms();
        if self.config.hold_enabled && now.saturating_sub(self.last_hold_ms) >= 20_000 {
            let est = self.estimate();
            if est.count >= 4 {
                let shown = est.shown(self.config.trim_outliers);
                let limit = self.config.hold_secs();
                if shown.abs() >= limit {
                    let delta = stats::correction_secs(shown, self.config.smoothing);
                    self.last_hold_ms = now;
                    self.last_auto_ms = now;
                    self.ask(delta, format!("kept inside {}", self.config.hold_label()));
                    return;
                }
            }
        }
        if !self.config.auto_correct {
            return;
        }
        let mode = AutoMode::parse(&self.config.auto_mode);
        if now.saturating_sub(self.last_auto_ms) < mode.wait_ms() {
            return;
        }
        let est = self.estimate();
        if est.count < 4 {
            return;
        }
        let shown = est.shown(self.config.trim_outliers);
        if mode == AutoMode::Drift && shown.abs() < self.config.hold_secs() {
            return;
        }
        let delta = stats::correction_secs(shown, self.config.smoothing);
        self.last_auto_ms = now;
        self.ask(delta, format!("automatic · {}", mode.label()));
    }

    fn push_log(&mut self, line: String) {
        let stamp = protocol::fmt_clock(now_ms() as u32 % 86_400_000);
        self.log.push_front(format!("{stamp}  {line}"));
        while self.log.len() > 8 {
            self.log.pop_back();
        }
        self.notice = line;
    }

    fn start_listener(&mut self) {
        self.listener = None;
        let bind_ip: Ipv4Addr = self
            .config
            .bind
            .parse()
            .unwrap_or(Ipv4Addr::UNSPECIFIED);
        let addr = SocketAddr::new(bind_ip.into(), self.config.port);
        let multi = self
            .config
            .multicast
            .parse::<Ipv4Addr>()
            .ok()
            .filter(|ip| ip.is_multicast());
        if !self.config.multicast.is_empty() && multi.is_none() {
            self.link = "Multicast group is not a multicast IPv4 address.".into();
            self.link_ok = false;
            return;
        }
        self.link = format!("Opening port {}…", self.config.port);
        self.link_ok = false;
        self.relay.reset_counts();
        self.apply_relay();
        self.listener = Some(listener::spawn(addr, multi, self.relay.clone(), self.tx.clone()));
    }

    fn commit_shares(&mut self) {
        self.config.shares = self.valid_shares();
        config::save(&self.config);
        self.apply_relay();
    }

    fn apply_relay(&self) {
        let targets = self
            .config
            .shares
            .iter()
            .filter_map(|s| {
                let ip: Ipv4Addr = s.host.parse().ok()?;
                Some(SocketAddr::new(ip.into(), s.port))
            })
            .collect();
        self.relay.set(self.config.share, targets);
    }

    fn valid_shares(&self) -> Vec<config::ShareTarget> {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        let listen = self.listen_addr();
        for draft in &self.drafts {
            let Ok(port) = draft.port_text.parse::<u16>() else { continue };
            if port == 0 {
                continue;
            }
            let host = draft.host.trim().to_string();
            let Ok(ip) = host.parse::<Ipv4Addr>() else { continue };
            let addr = SocketAddr::new(ip.into(), port);
            if listener::same_machine_port(addr, listen) {
                continue;
            }
            let key = (host.clone(), port);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let name = draft.name.trim();
            out.push(config::ShareTarget {
                name: if name.is_empty() { "Program".into() } else { name.to_string() },
                host,
                port,
            });
        }
        out
    }

    fn listen_addr(&self) -> SocketAddr {
        let ip = self.config.bind.parse::<Ipv4Addr>().unwrap_or(Ipv4Addr::UNSPECIFIED);
        SocketAddr::new(ip.into(), self.config.port)
    }

    fn next_free_port(&self) -> u16 {
        let used: Vec<u16> = std::iter::once(self.config.port)
            .chain(self.drafts.iter().filter_map(|d| d.port_text.parse().ok()))
            .collect();
        (2238..=2400).find(|p| !used.contains(p)).unwrap_or(2238)
    }

    fn fresh_program(&self, first: bool) -> ShareDraft {
        ShareDraft {
            name: if first { "QSO Director".into() } else { format!("Program {}", self.drafts.len() + 1) },
            host: "127.0.0.1".into(),
            port_text: self.next_free_port().to_string(),
        }
    }

    fn row_problem(&self, draft: &ShareDraft) -> Option<String> {
        if !self.config.share {
            return None;
        }
        let port: u16 = match draft.port_text.parse() {
            Ok(p) if p > 0 => p,
            _ => return Some("Enter a port number.".into()),
        };
        let Ok(ip) = draft.host.trim().parse::<Ipv4Addr>() else {
            return Some("Enter an address like 127.0.0.1.".into());
        };
        let addr = SocketAddr::new(ip.into(), port);
        if listener::same_machine_port(addr, self.listen_addr()) {
            return Some(format!(
                "Port {port} is where WS sends. Use another port, such as {}.",
                self.next_free_port()
            ));
        }
        let dup = self
            .drafts
            .iter()
            .filter(|d| d.host.trim() == draft.host.trim() && d.port_text == draft.port_text)
            .count()
            > 1;
        if dup {
            return Some("Another row already uses this address and port.".into());
        }
        None
    }

    fn drain(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                NetEvent::Listening(addr) => {
                    self.link = format!("Listening for WS on port {}", addr.port());
                    self.link_ok = true;
                }
                NetEvent::BindError(err) => {
                    self.link = err;
                    self.link_ok = false;
                    self.listener = None;
                }
                NetEvent::Heartbeat { id, version } => {
                    self.client = if version.is_empty() {
                        id
                    } else {
                        format!("{id} {version}")
                    };
                }
                NetEvent::Status { dial_hz, mode, de_call } => {
                    let who = if de_call.is_empty() { String::new() } else { format!("  {de_call}") };
                    self.radio = format!("{mode}  {} MHz{who}", protocol::fmt_mhz(dial_hz));
                }
                NetEvent::Decode(decode) => self.push_decode(decode),
                NetEvent::Clear => {
                    self.rows.clear();
                    self.selected = None;
                }
            }
        }
    }

    fn push_decode(&mut self, decode: Decode) {
        if !decode.new || !decode.dt.is_finite() {
            return;
        }
        if self.config.exclude_off_air && decode.off_air {
            return;
        }
        let station = stats::sender_of(&decode.message);
        let cq = stats::is_cq(&decode.message);
        let id = self.next_id;
        self.next_id += 1;
        self.decode_count += 1;
        self.rows.push_front(Row {
            id,
            station,
            cq,
            at_ms: now_ms(),
            decode,
        });
        while self.rows.len() > 400 {
            self.rows.pop_back();
        }
    }

    fn passes(&self, row: &Row) -> bool {
        if self.config.cq_only && !row.cq {
            return false;
        }
        if self.config.exclude_low_confidence && row.decode.low_confidence {
            return false;
        }
        true
    }

    fn selected_row(&self) -> Option<&Row> {
        let id = self.selected?;
        self.rows.iter().find(|r| r.id == id)
    }

    fn estimate(&self) -> Estimate {
        let samples: Vec<Sample> = self
            .rows
            .iter()
            .filter(|r| self.passes(r))
            .map(|r| Sample {
                dt: r.decode.dt,
                station: r.station.clone(),
                at_ms: r.at_ms,
            })
            .collect();
        stats::estimate(
            &samples,
            &StatsOpts {
                now_ms: now_ms(),
                max_age_ms: self.config.max_age_secs.saturating_mul(1000),
                per_station: self.config.per_station,
                trim: self.config.trim_outliers,
                sigma: self.config.sigma,
            },
        )
    }

    fn view(&self) -> Element<'_, Message> {
        set_paint(scheme_paint(&self.config.scheme));
        responsive(|size| self.page(size.width)).into()
    }

    fn page(&self, width: f32) -> Element<'_, Message> {
        let est = self.estimate();
        let content_w = (width - 32.0).max(280.0);
        let columnar = content_w < 780.0;
        let column_w = if columnar {
            content_w
        } else {
            (content_w * 0.44).clamp(320.0, 520.0)
        };
        let body: Element<'_, Message> = if self.show_settings {
            self.settings_page()
        } else if columnar {
            column![self.side(&est, true, column_w), self.table(true)]
                .spacing(12)
                .width(Length::Fill)
                .into()
        } else {
            row![
                container(self.side(&est, false, column_w))
                    .width(column_w)
                    .height(Length::Fill),
                self.table(false),
            ]
            .spacing(16)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        };
        let page = column![self.header(columnar), body]
            .spacing(12)
            .width(Length::Fill);
        let frame = container(page.padding(16))
            .width(Length::Fill)
            .height(if columnar { Length::Shrink } else { Length::Fill })
            .style(|_| container::Style {
                background: Some(Background::Color(paint().bg)),
                text_color: Some(paint().fg),
                ..container::Style::default()
            });
        if columnar {
            scrollable(frame).height(Length::Fill).width(Length::Fill).into()
        } else {
            frame.into()
        }
    }

    fn link_line(&self) -> Element<'_, Message> {
        let dot = if self.link_ok { paint().accent } else { paint().amber };
        row![
            container("").width(8).height(8).style(move |_| container::Style {
                background: Some(Background::Color(dot)),
                border: Border { radius: 4.0.into(), ..Border::default() },
                ..container::Style::default()
            }),
            text(self.link.clone()).size(13).color(if self.link_ok { paint().fg } else { paint().amber }),
            text(self.client.clone()).size(13).color(paint().muted),
            text(self.radio.clone()).size(13).font(MONO).color(paint().muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    fn header(&self, narrow: bool) -> Element<'_, Message> {
        let title = row![
            image(image::Handle::from_bytes(
                include_bytes!("../assets/bandtime-48.png").as_slice(),
            ))
            .width(42)
            .height(42),
            text("BandTime").size(22).font(sans_bold()).color(paint().fg),
            text(env!("CARGO_PKG_VERSION")).size(12).color(paint().muted),
            text("G3BAM").size(12).color(paint().muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let mut status = column![title, self.link_line()].spacing(4);
        if !narrow {
            status = status.push(text("FT8 clock from the band").size(14).color(paint().muted));
        }
        let settings = field_button(
            if self.show_settings { "Back" } else { "Settings" },
            Message::ToggleSettings,
            false,
        );
        if narrow {
            column![status, settings].spacing(8).width(Length::Fill).into()
        } else {
            row![status, iced::widget::space().width(Length::Fill), settings]
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into()
        }
    }

    fn share_panel(&self) -> Element<'_, Message> {
        let snap = self.relay.snapshot();
        let status = if !self.config.share {
            "Off. Only BandTime hears WSJT-X (WS). Turn this on to repeat messages to other programs.".to_string()
        } else if self.config.shares.is_empty() {
            "On, but no program has a usable port yet.".to_string()
        } else {
            let ws = match snap.ws {
                Some(addr) => format!("Sending answers back to WSJT-X (WS) at {addr}"),
                None => "Waiting for the first message from WSJT-X (WS)".to_string(),
            };
            let err = if snap.last_error.is_empty() {
                String::new()
            } else {
                format!("  {}", snap.last_error)
            };
            format!(
                "{ws}.  {} copies sent, {} answers returned.{err}",
                snap.copies, snap.replies
            )
        };
        let status_color = if snap.last_error.is_empty() { paint().muted } else { paint().amber };

        let mut list = column![].spacing(6);
        for (i, draft) in self.drafts.iter().enumerate() {
            let warn = self.row_problem(draft);
            let mut line = column![row![
                labeled_input_at("Program", &draft.name, move |v| Message::ShareName(i, v), Length::Fill),
                labeled_input_at("Address", &draft.host, move |v| Message::ShareHost(i, v), Length::Fixed(120.0)),
                labeled_input_at("Its port", &draft.port_text, move |v| Message::SharePort(i, v), Length::Fixed(72.0)),
                ghost_button("Remove", Message::ShareRemove(i)),
            ]
            .spacing(8)
            .align_y(Alignment::End)];
            if let Some(warn) = warn {
                line = line.push(text(warn).size(12).color(paint().amber));
            }
            list = list.push(line.spacing(2));
        }
        let programs: Element<'_, Message> = if self.drafts.is_empty() {
            text("No other programs yet.").size(13).color(paint().muted).into()
        } else if self.drafts.len() > 3 {
            scrollable(list).height(Length::Fixed(168.0)).into()
        } else {
            list.into()
        };

        container(
            column![
                row![
                    check_row(
                        self.config.share,
                        "Share WSJT-X (WS) messages with other programs",
                        Message::ShareToggle,
                    ),
                    iced::widget::space().width(Length::Fill),
                    ghost_button("Add a program", Message::ShareAdd),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text("The address and port are in Listening, just above. WSJT-X (WS) can only send to one place, so other programs each get their own port in the list.")
                    .size(13)
                    .color(paint().muted),
                text("BandTime repeats every message to those programs, and sends their answers back to WSJT-X (WS). Logging, calling a station, and halt-transmit keep working. BandTime still answers WSJT-X (WS) itself, including while you step the clock.")
                    .size(13)
                    .color(paint().muted),
                programs,
                row![
                    labeled_input("Multicast group", &self.multi_text, Message::MultiChanged, Length::Fixed(150.0)),
                    text("Leave this blank. A group such as 239.255.0.1 is not received by QSO Director or most loggers. Press Listen after changing the address, the port, or this field.")
                        .size(12)
                        .color(paint().muted)
                        .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::End),
                text(status).size(12).font(MONO).color(status_color),
            ]
            .spacing(8),
        )
        .padding(14)
        .width(Length::Fill)
        .style(|_| card_style())
        .into()
    }

    fn side(&self, est: &Estimate, compact: bool, column_w: f32) -> Element<'_, Message> {
        let shown = if est.count == 0 { None } else { Some(est.shown(self.config.trim_outliers)) };
        let big = match shown {
            Some(v) => format!("{v:+.3}"),
            None => "—.———".into(),
        };
        let ms = match shown {
            Some(v) => format!("{:+.0} ms", v * 1000.0),
            None => "waiting for decodes".into(),
        };
        let verdict = match shown {
            Some(v) if v.abs() < 0.05 => "On time with the band".to_string(),
            Some(v) if v > 0.0 => "Clock is ahead — stations look late".to_string(),
            Some(_) => "Clock is behind — stations look early".to_string(),
            None => "WSJT-X has not sent a decode yet".to_string(),
        };
        let tone = match shown {
            Some(v) if v.abs() < 0.05 => paint().accent,
            Some(_) => paint().amber,
            None => paint().muted,
        };
        let detail = if est.count == 0 {
            "Average uses each station a few times, then drops wild DT values.".into()
        } else {
            format!(
                "{} samples   median {:+.3}   σ {:.3}{}",
                est.count,
                est.median,
                est.stdev,
                if est.dropped > 0 {
                    format!("   {} outlier{} set aside", est.dropped, if est.dropped == 1 { "" } else { "s" })
                } else {
                    String::new()
                }
            )
        };

        let ntp = match self.ntp {
            Some(true) => text("Automatic time is on. A step turns it off, otherwise the computer would put the old time back.").size(13).color(paint().amber),
            Some(false) if self.config.restore_ntp_on_exit => {
                text("Automatic time is off while BandTime is open. Closing the window turns it back on.").size(13).color(paint().muted)
            }
            Some(false) => text("Automatic time is off, so a correction stays until you turn it on again.").size(13).color(paint().muted),
            None => text("Could not ask the computer about automatic time.").size(13).color(paint().muted),
        };
        let (hms, zone_name) = clock::format_zoned_hms(&self.config.timezone);
        let aspect = meter::HEIGHT as f32 / meter::WIDTH as f32;
        let meter_h = ((column_w - 32.0).max(200.0) * aspect).clamp(140.0, 520.0);
        let meter: Element<'_, Message> = if let Some(handle) = &self.meter {
            image(handle.clone())
                .width(Length::Fill)
                .height(meter_h)
                .content_fit(iced::ContentFit::Fill)
                .into()
        } else {
            iced::widget::Space::new().height(meter_h).into()
        };

        let content = column![
                row![
                    column![
                        text("AVERAGE DT").size(12).font(sans_bold()).color(paint().accent),
                        text(big).size(32).font(MONO).color(tone),
                        text(ms).size(14).font(MONO).color(tone),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    column![
                        text("ATOMIC TIME").size(12).font(sans_bold()).color(paint().accent),
                        text(hms).size(26).font(MONO).color(paint().fg),
                        text(zone_name).size(11).color(paint().muted),
                        text("The computer clock, in the location from Settings.").size(11).color(paint().muted),
                    ]
                    .spacing(2)
                    .align_x(iced::alignment::Horizontal::Right)
                    .width(Length::Fill),
                ]
                .width(Length::Fill)
                .align_y(Alignment::Start),
                meter,
                text(verdict).size(14).color(paint().fg),
                text(detail).size(12).color(paint().muted),
                iced::widget::Space::new().height(8),
                text(format!("Strength {:.0}%", self.config.smoothing * 100.0)).size(13).color(paint().muted),
                slider(0.2f32..=1.0, self.config.smoothing as f32, Message::Smoothing).step(0.05_f32),
                text("100% steps the clock by the full average. Less than that eases it.").size(12).color(paint().muted),
                accent_button_fill(
                    if self.busy { "Setting the clock…" } else { "Apply average" },
                    Message::ApplyAverage,
                ),
                ghost_button_fill(
                    if self.busy { "Working…" } else { "Set clock from atomic time" },
                    Message::AtomicNow,
                ),
                check_row(self.config.auto_correct, "Automatic correction", Message::AutoToggle),
                pick_list(
                    AutoMode::ALL,
                    Some(AutoMode::parse(&self.config.auto_mode)),
                    Message::AutoMode,
                )
                .width(Length::Fill)
                .text_size(13)
                .text_line_height(1.0)
                .font(SANS)
                .padding([6, 10]),
                text(format!(
                    "Red on the meter is outside {}. Automatic correction uses the average and the strength above.",
                    self.config.hold_label()
                ))
                .size(12)
                .color(paint().muted),
                row![
                    nudge_button("−100", Message::Nudge(-100)),
                    nudge_button("−20", Message::Nudge(-20)),
                    nudge_button("+20", Message::Nudge(20)),
                    nudge_button("+100", Message::Nudge(100)),
                ]
                .spacing(6)
                .width(Length::Fill),
                text("Manual nudge, milliseconds").size(12).color(paint().muted),
                ntp,
            ]
            .spacing(8)
            .padding(16)
            .width(Length::Fill);
        let inner: Element<'_, Message> = if compact {
            content.into()
        } else {
            // spacing embeds the scrollbar beside the text so it no longer covers the right edge
            scrollable(content)
                .spacing(0)
                .height(Length::Fill)
                .width(Length::Fill)
                .into()
        };
        container(inner)
            .width(Length::Fill)
            .height(if compact { Length::Shrink } else { Length::Fill })
            .style(|_| card_style())
            .into()
    }

    fn listen_box(&self) -> Element<'_, Message> {
        boxed(column![
            text("Listening").size(16).font(sans_bold()).color(paint().fg),
            row![
                labeled_input("Listen address", &self.bind_text, Message::BindChanged, Length::Fill),
                labeled_input("Port", &self.port_text, Message::PortChanged, Length::Fixed(84.0)),
                field_button("Listen", Message::Listen, true),
            ]
            .spacing(8)
            .align_y(Alignment::End),
            self.link_line(),
            text("Use 127.0.0.1 when WSJT-X (WS) is on this computer, or 0.0.0.0 for every address on this computer. The port must match WSJT-X (WS) → Settings → Reporting. Press Listen after a change. The line above stays on the main window as well.")
                .size(13)
                .color(paint().muted),
        ].spacing(8))
    }

    fn colour_box(&self) -> Element<'_, Message> {
        let current = scheme_id(&self.config.scheme);
        boxed(column![
            text("Colours").size(16).font(sans_bold()).color(paint().fg),
            text("The list is on the page, not hidden in a menu. System follows Plasma, light or dark.")
                .size(13)
                .color(paint().muted),
            option_button(current == "system", "System", "The same light or dark choice as the desktop.", Message::Scheme("system")),
            option_button(current == "bandtime", "BandTime", "Green on dark, the look BandTime ships with.", Message::Scheme("bandtime")),
            option_button(current == "wsjtx", "Beside WSJT-X", "Light grey and blue, so it sits next to WSJT-X.", Message::Scheme("wsjtx")),
            option_button(current == "night", "Night desk", "Dark blue, for a late session.", Message::Scheme("night")),
            option_button(current == "paper", "Paper", "Warm light page, for a bright room.", Message::Scheme("paper")),
            option_button(current == "contrast", "High contrast", "Black, white, and yellow. Easier in glare.", Message::Scheme("contrast")),
        ].spacing(8))
    }

    fn settings_page(&self) -> Element<'_, Message> {
        let selected = self.zones.iter().find(|z| *z == &self.config.timezone);
        let logs = column(self.log.iter().map(|line| {
            text(line.clone()).size(12).font(MONO).color(paint().muted).into()
        }));
        let page = column![
            text("SETTINGS").size(12).font(sans_bold()).color(paint().accent),
            self.listen_box(),
            self.share_panel(),
            boxed(column![
                text("Location").size(16).font(sans_bold()).color(paint().fg),
                text("This does not change atomic time. It only chooses how the atomic clock on the main window is written for your town. Pick the time zone you live in.")
                    .size(13)
                    .color(paint().muted),
                pick_list(self.zones.as_slice(), selected, Message::Zone)
                    .width(Length::Fill)
                    .text_size(13)
                    .text_line_height(1.0)
                    .font(SANS)
                    .padding([6, 10]),
                row![
                    labeled_input_at("Other time zone", &self.zone_text, Message::ZoneTyped, Length::Fill),
                    ghost_button("Use", Message::ZoneApply),
                ]
                .spacing(8)
                .align_y(Alignment::End),
            ].spacing(8)),
            boxed(column![
                text("Atomic clock").size(16).font(sans_bold()).color(paint().fg),
                check_row(
                    self.config.atomic_on_start,
                    "Set the clock from atomic time when BandTime opens",
                    Message::AtomicOnStart,
                ),
                check_row(
                    self.config.restore_ntp_on_exit,
                    "Turn automatic time back on when BandTime closes",
                    Message::RestoreNtp,
                ),
                text("Both are on so a drifted computer clock does not stop FT8 from decoding. Closing the window gives timekeeping back to the computer.")
                    .size(12)
                    .color(paint().muted),
                ghost_button_fill(
                    if self.busy { "Working…" } else { "Set clock from atomic time now" },
                    Message::AtomicNow,
                ),
            ].spacing(8)),
            boxed(column![
                text("Band limit").size(16).font(sans_bold()).color(paint().fg),
                check_row(
                    self.config.hold_enabled,
                    "Keep the average inside the red lines",
                    Message::HoldToggle,
                ),
                text("Both limits are listed here. The meter turns red outside the one you pick, as soon as you pick it.")
                    .size(13)
                    .color(paint().muted),
                option_button(
                    HoldChoice::from_ms(self.config.hold_ms) == HoldChoice::Ms100,
                    "±100 ms",
                    "The usual target, and the default.",
                    Message::HoldPicked(HoldChoice::Ms100),
                ),
                option_button(
                    HoldChoice::from_ms(self.config.hold_ms) == HoldChoice::Ms50,
                    "±50 ms",
                    "Tighter. Red starts closer to zero.",
                    Message::HoldPicked(HoldChoice::Ms50),
                ),
                text("The scale still runs from −200 ms to +200 ms.")
                    .size(12)
                    .color(paint().muted),
            ].spacing(8)),
            boxed(column![
                text("Decodes").size(16).font(sans_bold()).color(paint().fg),
                check_row(self.config.trim_outliers, "Trim outliers", Message::Trim),
                check_row(
                    self.config.exclude_low_confidence,
                    "Ignore low confidence",
                    Message::ExcludeLow,
                ),
                text("Trim outliers sets aside decodes that are wildly off. Ignore low confidence leaves out the faint ones WSJT-X marks.")
                    .size(12)
                    .color(paint().muted),
                text(format!("Window {} min", self.config.max_age_secs / 60)).size(13).color(paint().fg),
                text("How long a decode stays in the average. Older ones drop out. A shorter window follows a changing band sooner.")
                    .size(12)
                    .color(paint().muted),
                slider(1.0f32..=30.0, (self.config.max_age_secs / 60) as f32, Message::Age).step(1.0_f32),
                text(format!("Max {} decodes per station", self.config.per_station)).size(13).color(paint().fg),
                text("How many times one station can count. This stops one loud local station from pulling the average off on its own.")
                    .size(12)
                    .color(paint().muted),
                slider(1.0f32..=12.0, self.config.per_station as f32, Message::PerStation).step(1.0_f32),
            ].spacing(8)),
            self.colour_box(),
            accent_button_fill("Back to the band", Message::ToggleSettings),
            boxed(column![
                text("Steps").size(16).font(sans_bold()).color(paint().fg),
                logs,
            ].spacing(6)),
        ]
        .spacing(8)
        .padding(16)
        .width(Length::Fill);

        container(scrollable(page).spacing(0).height(Length::Fill).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| card_style())
            .into()
    }

    fn table(&self, compact: bool) -> Element<'_, Message> {
        let header = row![
            cell("UTC", 72.0, paint().muted, true),
            cell("dB", 44.0, paint().muted, true),
            cell("DT", 58.0, paint().accent, true),
            cell("Freq", 58.0, paint().muted, true),
            cell_fill("Message", paint().muted, true),
        ]
        .spacing(8)
        .padding([4, 8])
        .width(Length::Fill);

        let mut list = column![].spacing(2);
        let mut visible = 0usize;
        for row in &self.rows {
            if !self.passes(row) {
                continue;
            }
            visible += 1;
            let selected = self.selected == Some(row.id);
            let dt_color = if row.decode.dt.abs() < 0.05 { paint().accent } else { paint().amber };
            let fg = if row.decode.low_confidence { paint().muted } else { paint().fg };
            let line = row![
                cell(&protocol::fmt_clock(row.decode.time_ms), 72.0, fg, false),
                cell(&format!("{:+}", row.decode.snr), 44.0, fg, false),
                cell(&format!("{:+.2}", row.decode.dt), 58.0, dt_color, false),
                cell(&row.decode.delta_freq.to_string(), 58.0, fg, false),
                cell_fill(&row.decode.message, fg, false),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            list = list.push(
                button(line)
                    .width(Length::Fill)
                    .padding([6, 8])
                    .on_press(Message::Select(row.id))
                    .style(move |_theme, status| row_button(selected, status)),
            );
        }

        let body: Element<'_, Message> = if visible == 0 {
            column![
                text("No decodes in the window").size(16).font(sans_bold()).color(paint().fg),
                text("In WS open Settings → Reporting. Set UDP Server to 127.0.0.1 and the port to the number above. Leave “Accept UDP requests” checked, then press Listen. If a logger also needs the messages, turn on sharing and give that logger its own port.")
                    .size(14)
                    .color(paint().muted),
                text("A positive DT means that station arrived late, so this computer’s clock is ahead of them. Sync sets the clock back by that DT.")
                    .size(14)
                    .color(paint().muted),
            ]
            .spacing(8)
            .padding(12)
            .into()
        } else {
            scrollable(list.width(Length::Fill))
                .spacing(0)
                .height(if compact { Length::Fixed(420.0) } else { Length::Fill })
                .width(Length::Fill)
                .into()
        };

        let sync_label = if let Some(row) = self.selected_row() {
            format!("Sync clock to {} ({:+.0} ms)", row.station, -row.decode.dt * 1000.0)
        } else {
            "Select a decode to sync".into()
        };
        let sync: Element<'_, Message> = if self.selected.is_some() && !self.busy {
            accent_button(&sync_label, Message::SyncSelected)
        } else {
            button(text(sync_label).size(14).color(paint().muted))
                .padding([10, 14])
                .style(|_t, _s| button::Style {
                    background: Some(Background::Color(paint().surface_2)),
                    text_color: paint().muted,
                    border: border(6.0, paint().line),
                    ..button::Style::default()
                })
                .into()
        };

        container(
            column![
                row![
                    text("BAND ACTIVITY").size(12).font(sans_bold()).color(paint().accent),
                    iced::widget::space().width(Length::Fill),
                    check_row(self.config.cq_only, "CQ only", Message::CqOnly),
                    ghost_button("Clear", Message::ClearDecodes),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text("DT is the column WSJT-X prints between dB and frequency. Click a row, then sync the clock to that station.")
                    .size(13)
                    .color(paint().muted),
                header,
                body,
                row![sync, text(format!("{} decodes", self.decode_count)).size(12).color(paint().muted)]
                    .spacing(12)
                    .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| card_style())
        .into()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn boxed<'a>(inner: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(inner.into()).padding(12).width(Length::Fill).style(|_| card_style()).into()
}

fn card_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(paint().surface)),
        text_color: Some(paint().fg),
        border: border(10.0, paint().line),
        ..container::Style::default()
    }
}

fn border(radius: f32, color: Color) -> Border {
    Border { color, width: 1.0, radius: radius.into() }
}

fn cell(value: &str, width: f32, color: Color, header: bool) -> Element<'static, Message> {
    text(value.to_string())
        .font(if header { sans_bold() } else { MONO })
        .size(if header { 12.0 } else { 14.0 })
        .color(color)
        .width(width)
        .into()
}

fn cell_fill(value: &str, color: Color, header: bool) -> Element<'static, Message> {
    text(value.to_string())
        .font(if header { sans_bold() } else { MONO })
        .size(if header { 12.0 } else { 14.0 })
        .color(color)
        .width(Length::Fill)
        .into()
}

fn labeled_input<'a>(
    label: &'static str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'static,
    width: impl Into<Length>,
) -> Element<'a, Message> {
    labeled_input_at(label, value, on_input, width)
}

fn labeled_input_at<'a>(
    label: &'static str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'static,
    width: impl Into<Length>,
) -> Element<'a, Message> {
    column![
        text(label).size(11).color(paint().muted).font(SANS),
        text_input("", value)
            .on_input(on_input)
            .width(width)
            .size(13)
            .line_height(1.3)
            .padding([6, 8])
            .font(MONO),
    ]
    .spacing(2)
    .into()
}

fn centered_label(label: &str, color: Color, bold: bool) -> iced::widget::Text<'static> {
    let mut widget = text(label.to_string())
        .size(13)
        .line_height(1.0)
        .color(color)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    if bold {
        widget = widget.font(sans_bold());
    } else {
        widget = widget.font(SANS);
    }
    widget
}

fn scheme_id(raw: &str) -> &'static str {
    match raw {
        "system" => "system",
        "wsjtx" => "wsjtx",
        "night" => "night",
        "paper" => "paper",
        "contrast" => "contrast",
        _ => "bandtime",
    }
}

fn option_button(on: bool, title: &'static str, note: &'static str, msg: Message) -> Element<'static, Message> {
    let title_c = if on { paint().accent_ink } else { paint().fg };
    let note_c = if on { paint().accent_ink } else { paint().muted };
    button(
        column![
            text(title).size(14).font(sans_bold()).color(title_c),
            text(note).size(12).color(note_c),
        ]
        .spacing(2)
        .width(Length::Fill),
    )
    .on_press(msg)
    .padding([8, 12])
    .width(Length::Fill)
    .style(move |_theme, status| if on { accent_style(status) } else { ghost_style(status) })
    .into()
}

fn accent_style(status: button::Status) -> button::Style {
    let p = paint();
    let bg = match status {
        button::Status::Hovered => p.accent_hover,
        button::Status::Pressed => p.accent_press,
        _ => p.accent,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: p.accent_ink,
        border: border(6.0, Color::TRANSPARENT),
        ..button::Style::default()
    }
}

fn accent_button(label: &str, msg: Message) -> Element<'static, Message> {
    button(centered_label(label, paint().accent_ink, true))
        .on_press(msg)
        .padding([6, 14])
        .style(|_theme, status| accent_style(status))
        .into()
}

fn accent_button_fill(label: &str, msg: Message) -> Element<'static, Message> {
    button(centered_label(label, paint().accent_ink, true).width(Length::Fill))
        .on_press(msg)
        .padding([6, 12])
        .width(Length::Fill)
        .style(|_theme, status| accent_style(status))
        .into()
}

fn check_row(on: bool, label: &'static str, to_msg: fn(bool) -> Message) -> Element<'static, Message> {
    row![
        checkbox(on).size(16).on_toggle(to_msg),
        button(text(label).size(14).line_height(1.0).font(SANS).color(paint().fg))
            .on_press(to_msg(!on))
            .padding(0)
            .style(|_theme, _status| button::Style {
                background: None,
                text_color: paint().fg,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..button::Style::default()
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn ghost_button_fill(label: &str, msg: Message) -> Element<'static, Message> {
    button(centered_label(label, paint().fg, false).width(Length::Fill))
        .on_press(msg)
        .padding([6, 12])
        .width(Length::Fill)
        .style(|_theme, status| {
            let bg = match status {
                button::Status::Hovered => paint().ghost_hover,
                _ => paint().surface_2,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: paint().fg,
                border: border(6.0, paint().line),
                ..button::Style::default()
            }
        })
        .into()
}

fn nudge_button(label: &str, msg: Message) -> Element<'static, Message> {
    button(centered_label(label, paint().fg, false).width(Length::Fill))
        .on_press(msg)
        .padding([6, 4])
        .width(Length::Fill)
        .style(|_theme, status| {
            let bg = match status {
                button::Status::Hovered => paint().ghost_hover,
                _ => paint().surface_2,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: paint().fg,
                border: border(6.0, paint().line),
                ..button::Style::default()
            }
        })
        .into()
}

fn field_button(label: &str, msg: Message, accent: bool) -> Element<'static, Message> {
    let ink = if accent { paint().accent_ink } else { paint().fg };
    button(
        text(label.to_string())
            .size(13)
            .line_height(1.3)
            .font(if accent { sans_bold() } else { SANS })
            .color(ink),
    )
    .on_press(msg)
    .padding([6, 12])
    .style(move |_theme, status| if accent { accent_style(status) } else { ghost_style(status) })
    .into()
}

fn ghost_style(status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => paint().ghost_hover,
        _ => paint().surface_2,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: paint().fg,
        border: border(6.0, paint().line),
        ..button::Style::default()
    }
}

fn ghost_button(label: &str, msg: Message) -> Element<'static, Message> {
    button(
        text(label.to_string())
            .size(13)
            .line_height(1.3)
            .font(SANS)
            .color(paint().fg),
    )
    .on_press(msg)
    .padding([6, 12])
    .style(|_theme, status| ghost_style(status))
    .into()
}

fn row_button(selected: bool, status: button::Status) -> button::Style {
    let bg = if selected {
        paint().select
    } else if matches!(status, button::Status::Hovered) {
        paint().surface_2
    } else {
        Color::TRANSPARENT
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: paint().fg,
        border: Border {
            radius: 4.0.into(),
            width: if selected { 1.0 } else { 0.0 },
            color: if selected { paint().accent } else { Color::TRANSPARENT },
        },
        ..button::Style::default()
    }
}
