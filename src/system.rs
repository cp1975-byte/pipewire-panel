//! Reads the GT-1000's state from Linux (ALSA, PipeWire) and applies settings.
//! Everything here is read-only except the `apply_*` / `create_*` / `remove_*` calls,
//! which only change the running audio session (undone by "Repor" or a restart).

use crate::mechanics::{AUDIO_PAIRS, USB_PRODUCT, USB_VENDOR};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct StreamInfo {
    pub status: String,
    pub format: String,
    pub channels: u32,
    pub rates: Vec<u32>,
    pub bits: u32,
}

#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub card: u32,
    pub card_id: String,
    pub long_name: String,
    pub playback: Option<StreamInfo>,
    pub capture: Option<StreamInfo>,
}

#[derive(Clone, Debug, Default)]
pub struct MidiPort {
    pub hw: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub device: Option<DeviceInfo>,
    pub midi: Vec<MidiPort>,
    pub pipewire: BTreeMap<String, String>,
    pub pipewire_found: bool,
    pub sink: Option<String>,
    pub source: Option<String>,
    pub split_modules: Vec<u32>,
    pub sinks: Vec<AudioDev>,
    pub sources: Vec<AudioDev>,
    pub default_sink: String,
    pub default_source: String,
    pub config_saved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AudioDev {
    pub name: String,
    pub description: String,
    pub state: String,
    pub volume: f32,
    pub mute: bool,
}

impl Snapshot {
    pub fn pw_u32(&self, key: &str) -> u32 {
        self.pipewire
            .get(key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }
}

/// Run a program with a short time limit and return its standard output.
fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                child.stdout.take()?.read_to_string(&mut out).ok()?;
                return if status.success() { Some(out) } else { None };
            }
            Ok(None) if start.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn find_card() -> Option<u32> {
    let wanted = format!("{USB_VENDOR}:{USB_PRODUCT}");
    let entries = fs::read_dir("/proc/asound").ok()?;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(n) = name.strip_prefix("card").and_then(|n| n.parse::<u32>().ok()) {
            if let Ok(id) = fs::read_to_string(e.path().join("usbid")) {
                if id.trim().eq_ignore_ascii_case(&wanted) {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn parse_stream(text: &str, section: &str) -> Option<StreamInfo> {
    let start = text.find(&format!("{section}:"))?;
    let rest = &text[start + section.len() + 1..];
    // The section ends at the next top-level heading (a line without indentation).
    let mut body = String::new();
    for line in rest.lines().skip(1) {
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        body.push_str(line);
        body.push('\n');
    }
    let mut info = StreamInfo::default();
    for line in body.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("Status:") {
            info.status = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Format:") {
            if info.format.is_empty() {
                info.format = v.trim().to_string();
            }
        } else if let Some(v) = l.strip_prefix("Channels:") {
            info.channels = info.channels.max(v.trim().parse().unwrap_or(0));
        } else if let Some(v) = l.strip_prefix("Rates:") {
            for r in v.split(',') {
                if let Ok(r) = r.trim().parse::<u32>() {
                    if !info.rates.contains(&r) {
                        info.rates.push(r);
                    }
                }
            }
        } else if let Some(v) = l.strip_prefix("Bits:") {
            info.bits = info.bits.max(v.trim().parse().unwrap_or(0));
        }
    }
    info.rates.sort_unstable();
    Some(info)
}

fn read_device(card: u32) -> DeviceInfo {
    let base = format!("/proc/asound/card{card}");
    let card_id = fs::read_to_string(format!("{base}/id"))
        .unwrap_or_default()
        .trim()
        .to_string();
    let long_name = fs::read_to_string("/proc/asound/cards")
        .ok()
        .and_then(|t| {
            let lines: Vec<&str> = t.lines().collect();
            lines
                .iter()
                .position(|l| l.trim_start().starts_with(&format!("{card} [")))
                .and_then(|i| lines.get(i + 1).map(|s| s.trim().to_string()))
        })
        .unwrap_or_default();
    let stream = fs::read_to_string(format!("{base}/stream0")).unwrap_or_default();
    DeviceInfo {
        card,
        card_id,
        long_name,
        playback: parse_stream(&stream, "Playback"),
        capture: parse_stream(&stream, "Capture"),
    }
}

fn read_midi(card: u32) -> Vec<MidiPort> {
    let prefix = format!("hw:{card},");
    run("amidi", &["-l"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let _dir = parts.next()?;
            let hw = parts.next()?;
            if !hw.starts_with(&prefix) {
                return None;
            }
            Some(MidiPort {
                hw: hw.to_string(),
                name: parts.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}

fn read_pipewire() -> Option<BTreeMap<String, String>> {
    let out = run("pw-metadata", &["-n", "settings", "0"])?;
    let mut map = BTreeMap::new();
    for line in out.lines() {
        let key = line.split("key:'").nth(1).and_then(|s| s.split('\'').next());
        let value = line.split("value:'").nth(1).and_then(|s| s.split('\'').next());
        if let (Some(k), Some(v)) = (key, value) {
            map.insert(k.to_string(), v.to_string());
        }
    }
    Some(map)
}

fn find_pulse(kind: &str) -> Option<String> {
    run("pactl", &["list", "short", kind])?
        .lines()
        .filter_map(|l| l.split('\t').nth(1).map(str::to_string))
        .find(|n| {
            let low = n.to_lowercase();
            low.contains("gt-1000") && !low.ends_with(".monitor") && !low.starts_with("gt1000_")
        })
}

fn find_split_modules() -> Vec<u32> {
    run("pactl", &["list", "short", "modules"])
        .unwrap_or_default()
        .lines()
        .filter(|l| l.contains("gt1000_"))
        .filter_map(|l| l.split('\t').next()?.trim().parse().ok())
        .collect()
}

pub fn probe() -> Snapshot {
    let device = find_card().map(read_device);
    let midi = device.as_ref().map(|d| read_midi(d.card)).unwrap_or_default();
    let pw = read_pipewire();
    Snapshot {
        device,
        midi,
        pipewire_found: pw.is_some(),
        pipewire: pw.unwrap_or_default(),
        sink: find_pulse("sinks"),
        source: find_pulse("sources"),
        split_modules: find_split_modules(),
        sinks: list_devices("sinks"),
        sources: list_devices("sources"),
        default_sink: run("pactl", &["get-default-sink"]).unwrap_or_default().trim().to_string(),
        default_source: run("pactl", &["get-default-source"]).unwrap_or_default().trim().to_string(),
        config_saved: config_path().map(|p| p.exists()).unwrap_or(false),
    }
}

fn set_metadata(key: &str, value: u32) -> Result<(), String> {
    let v = value.to_string();
    run("pw-metadata", &["-n", "settings", "0", key, &v])
        .map(|_| ())
        .ok_or_else(|| format!("O PipeWire não aceitou {key} = {v}."))
}

/// Fix the system audio buffer (PipeWire quantum). 0 lets the system decide again.
pub fn apply_buffer(samples: u32) -> Result<(), String> {
    set_metadata("clock.force-quantum", samples)
}

/// Run the whole system at the given rate. 0 lets the system decide again.
pub fn apply_rate(rate: u32) -> Result<(), String> {
    set_metadata("clock.force-rate", rate)
}

const PULSE_CHANNELS: [&str; 6] = [
    "front-left",
    "front-right",
    "front-center",
    "lfe",
    "rear-left",
    "rear-right",
];

/// Split the 6-channel device into three stereo devices named like on Windows.
pub fn create_split(sink: Option<&str>, source: Option<&str>) -> Result<usize, String> {
    let mut made = 0;
    for (i, pair) in AUDIO_PAIRS.iter().enumerate() {
        let map = format!("{},{}", PULSE_CHANNELS[i * 2], PULSE_CHANNELS[i * 2 + 1]);
        let low = pair.to_lowercase();
        if let Some(master) = sink {
            let args = [
                "load-module".to_string(),
                "module-remap-sink".to_string(),
                format!("sink_name=gt1000_{low}_out"),
                format!("master={master}"),
                "channels=2".to_string(),
                "remix=no".to_string(),
                format!("master_channel_map={map}"),
                "channel_map=front-left,front-right".to_string(),
                format!("sink_properties=\"device.description='{pair} (GT-1000)'\""),
            ];
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            if run("pactl", &a).is_some() {
                made += 1;
            }
        }
        if let Some(master) = source {
            let args = [
                "load-module".to_string(),
                "module-remap-source".to_string(),
                format!("source_name=gt1000_{low}_in"),
                format!("master={master}"),
                "channels=2".to_string(),
                "remix=no".to_string(),
                format!("master_channel_map={map}"),
                "channel_map=front-left,front-right".to_string(),
                format!("source_properties=\"device.description='{pair} (GT-1000)'\""),
            ];
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            if run("pactl", &a).is_some() {
                made += 1;
            }
        }
    }
    if made == 0 {
        Err("Não foi possível criar os aparelhos MAIN, DRY e SUB.".into())
    } else {
        Ok(made)
    }
}

/// Play a short, quiet 440 Hz beep on one stereo pair (0 = channels 1-2,
/// 1 = 3-4, 2 = 5-6) of the 6-channel device, in the background.
pub fn play_test_tone(sink: &str, pair: usize) {
    let sink = sink.to_string();
    std::thread::spawn(move || {
        const RATE: usize = 48_000;
        let len = RATE; // one second
        let fade = RATE / 20;
        let mut pcm = Vec::with_capacity(len * 6 * 2);
        for n in 0..len {
            let env = (n.min(len - 1 - n).min(fade) as f32) / fade as f32;
            let s = (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.1 * env;
            let v = (s * i16::MAX as f32) as i16;
            for ch in 0..6 {
                let out = if ch / 2 == pair { v } else { 0 };
                pcm.extend_from_slice(&out.to_le_bytes());
            }
        }
        let child = Command::new("pacat")
            .args([
                "--playback",
                "--raw",
                &format!("--device={sink}"),
                "--format=s16le",
                "--rate=48000",
                "--channels=6",
                &format!("--channel-map={}", PULSE_CHANNELS.join(",")),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(&pcm);
            }
            let _ = child.wait();
        }
    });
}

pub fn remove_split(modules: &[u32]) {
    for m in modules {
        let id = m.to_string();
        let _ = run("pactl", &["unload-module", &id]);
    }
}

// ---------------------------------------------------------------------------
// General PipeWire panel
// ---------------------------------------------------------------------------

fn list_devices(kind: &str) -> Vec<AudioDev> {
    let Some(out) = run("pactl", &["-f", "json", "list", kind]) else {
        return vec![];
    };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&out)
    else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|d| {
            let name = d.get("name")?.as_str()?.to_string();
            if name.ends_with(".monitor") {
                return None;
            }
            let mut description = d
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if description.is_empty() || description == "(null)" {
                let props = d.get("properties");
                let prop = |k: &str| {
                    props
                        .and_then(|p| p.get(k))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty() && *s != "(null)")
                        .map(str::to_string)
                };
                description = match (prop("node.nick"), prop("device.description")) {
                    (Some(n), Some(dd)) => format!("{dd} — {n}"),
                    (Some(n), None) => n,
                    (None, Some(dd)) => dd,
                    (None, None) => name.clone(),
                };
            }
            let mut sum = 0.0;
            let mut n = 0.0;
            if let Some(serde_json::Value::Object(vol)) = d.get("volume") {
                for ch in vol.values() {
                    if let Some(p) = ch
                        .get("value_percent")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.trim_end_matches('%').trim().parse::<f32>().ok())
                    {
                        sum += p;
                        n += 1.0;
                    }
                }
            }
            Some(AudioDev {
                name,
                description,
                state: d.get("state").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                volume: if n > 0.0 { sum / n } else { 0.0 },
                mute: d.get("mute").and_then(|v| v.as_bool()).unwrap_or(false),
            })
        })
        .collect()
}

/// `kind` is "sink" or "source".
pub fn set_volume(kind: &str, name: &str, percent: f32) {
    let v = format!("{}%", percent.round() as i32);
    let _ = run("pactl", &[&format!("set-{kind}-volume"), name, &v]);
}

pub fn set_mute(kind: &str, name: &str, mute: bool) {
    let _ = run(
        "pactl",
        &[&format!("set-{kind}-mute"), name, if mute { "1" } else { "0" }],
    );
}

pub fn set_default(kind: &str, name: &str) {
    let _ = run("pactl", &[&format!("set-default-{kind}"), name]);
}

pub fn parse_rate_list(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter_map(|t| t.parse().ok())
        .collect()
}

pub fn config_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        std::path::PathBuf::from(home)
            .join(".config/pipewire/pipewire.conf.d/90-painel-gt1000.conf"),
    )
}

#[derive(Clone, Debug)]
pub struct Defaults {
    pub rate: u32,
    pub allowed: Vec<u32>,
    pub quantum: u32,
    pub min_quantum: u32,
    pub max_quantum: u32,
}

/// Write the permanent settings; they take effect when PipeWire restarts.
pub fn save_defaults(d: &Defaults) -> Result<(), String> {
    let path = config_path().ok_or("Não encontrei a pasta pessoal.")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut allowed = d.allowed.clone();
    if !allowed.contains(&d.rate) {
        allowed.push(d.rate);
    }
    allowed.sort_unstable();
    let list: Vec<String> = allowed.iter().map(u32::to_string).collect();
    let text = format!(
        "# Criado pelo Painel GT-1000 para Linux. Apague este ficheiro para voltar ao normal.\n\
         context.properties = {{\n    \
             default.clock.rate          = {}\n    \
             default.clock.allowed-rates = [ {} ]\n    \
             default.clock.quantum       = {}\n    \
             default.clock.min-quantum   = {}\n    \
             default.clock.max-quantum   = {}\n\
         }}\n",
        d.rate,
        list.join(" "),
        d.quantum,
        d.min_quantum,
        d.max_quantum
    );
    fs::write(&path, text).map_err(|e| e.to_string())
}

pub fn delete_defaults() -> Result<(), String> {
    match config_path() {
        Some(p) if p.exists() => fs::remove_file(p).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

/// Restart the sound server so saved settings take effect (sound stops for a moment).
pub fn restart_pipewire() -> Result<(), String> {
    Command::new("systemctl")
        .args(["--user", "restart", "wireplumber", "pipewire", "pipewire-pulse"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
