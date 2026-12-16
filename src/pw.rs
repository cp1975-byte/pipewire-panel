//! Reads and changes the PipeWire sound server through its own command-line tools
//! (pw-metadata, pw-link, pw-top, pactl, systemctl). Nothing here is permanent except
//! `save_defaults`, which writes one file in ~/.config/pipewire/pipewire.conf.d/.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn run_t(program: &str, args: &[&str], secs: u64) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = String::new();
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(secs) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    if let Ok(s) = reader.join() {
        out = s;
    }
    ok.then_some(out)
}

pub fn run(program: &str, args: &[&str]) -> Option<String> {
    run_t(program, args, 3)
}

fn json(args: &[&str]) -> Vec<Value> {
    let mut a = vec!["-f", "json"];
    a.extend_from_slice(args);
    match run("pactl", &a).and_then(|o| serde_json::from_str::<Value>(&o).ok()) {
        Some(Value::Array(v)) => v,
        _ => vec![],
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn prop(v: &Value, k: &str) -> Option<String> {
    v.get("properties")
        .and_then(|p| p.get(k))
        .and_then(|x| x.as_str())
        .filter(|x| !x.is_empty() && *x != "(null)")
        .map(str::to_string)
}

fn avg_volume(v: &Value) -> f32 {
    let mut sum = 0.0;
    let mut n = 0.0;
    if let Some(Value::Object(vol)) = v.get("volume") {
        for ch in vol.values() {
            if let Some(p) = ch
                .get("value_percent")
                .and_then(|x| x.as_str())
                .and_then(|x| x.trim_end_matches('%').trim().parse::<f32>().ok())
            {
                sum += p;
                n += 1.0;
            }
        }
    }
    if n > 0.0 {
        sum / n
    } else {
        0.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Device {
    pub index: u64,
    pub name: String,
    pub label: String,
    pub state: String,
    pub volume: f32,
    pub mute: bool,
    pub format: String,
}

#[derive(Clone, Debug, Default)]
pub struct Stream {
    pub index: u64,
    pub app: String,
    pub media: String,
    pub device: u64,
    pub volume: f32,
    pub mute: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Card {
    pub name: String,
    pub label: String,
    pub active: String,
    /// (profile name, label, available)
    pub profiles: Vec<(String, String, bool)>,
}

#[derive(Clone, Debug, Default)]
pub struct TopRow {
    pub state: String,
    #[allow(dead_code)]
    pub id: String,
    pub quantum: String,
    pub rate: String,
    pub wait: String,
    pub busy: String,
    pub errors: u64,
    pub name: String,
    pub follower: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub ok: bool,
    pub version: String,
    pub wp_version: String,
    pub services: Vec<(String, bool)>,
    pub settings: BTreeMap<String, String>,
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub default_sink: String,
    pub default_source: String,
    pub playback: Vec<Stream>,
    pub recording: Vec<Stream>,
    pub cards: Vec<Card>,
    pub out_ports: Vec<String>,
    pub in_ports: Vec<String>,
    pub links: Vec<(String, String)>,
    pub config_saved: bool,
}

impl Snapshot {
    pub fn num(&self, key: &str) -> u32 {
        self.settings
            .get(key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }
}

fn devices(kind: &str) -> Vec<Device> {
    json(&["list", kind])
        .iter()
        .filter_map(|d| {
            let name = s(d, "name");
            if name.ends_with(".monitor") {
                return None;
            }
            let mut label = s(d, "description");
            if label.is_empty() || label == "(null)" {
                label = match (prop(d, "device.description"), prop(d, "node.nick")) {
                    (Some(a), Some(b)) => format!("{a} — {b}"),
                    (Some(a), None) | (None, Some(a)) => a,
                    _ => name.clone(),
                };
            }
            Some(Device {
                index: d.get("index").and_then(|x| x.as_u64()).unwrap_or(0),
                label,
                state: s(d, "state"),
                volume: avg_volume(d),
                mute: d.get("mute").and_then(|x| x.as_bool()).unwrap_or(false),
                format: s(d, "sample_specification"),
                name,
            })
        })
        .collect()
}

fn streams(kind: &str, device_key: &str) -> Vec<Stream> {
    json(&["list", kind])
        .iter()
        .filter_map(|d| {
            let app = prop(d, "application.name")
                .or_else(|| prop(d, "node.name"))
                .unwrap_or_else(|| "Programa".into());
            // Skip the internal half of loopbacks and remaps.
            if prop(d, "node.virtual").is_some() || app.starts_with("output.") || app.starts_with("input.") {
                return None;
            }
            Some(Stream {
                index: d.get("index").and_then(|x| x.as_u64())?,
                media: prop(d, "media.name").unwrap_or_default(),
                device: d.get(device_key).and_then(|x| x.as_u64()).unwrap_or(0),
                volume: avg_volume(d),
                mute: d.get("mute").and_then(|x| x.as_bool()).unwrap_or(false),
                app,
            })
        })
        .collect()
}

fn pretty_profile(name: &str) -> String {
    if name == "off" {
        return "Desligado".into();
    }
    name.split('+')
        .map(|p| {
            let (dir, kind) = p.split_once(':').unwrap_or(("", p));
            let dir = match dir {
                "output" => "Saída",
                "input" => "Entrada",
                "pro-audio" => "Pro Audio",
                _ => dir,
            };
            format!("{dir} {}", kind.replace('-', " "))
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn cards() -> Vec<Card> {
    json(&["list", "cards"])
        .iter()
        .map(|c| {
            let mut profiles: Vec<(String, String, bool, i64)> = match c.get("profiles") {
                Some(Value::Object(m)) => m
                    .iter()
                    .map(|(k, p)| {
                        let mut label = s(p, "description");
                        if label.is_empty() || label == "(null)" {
                            label = pretty_profile(k);
                        }
                        (
                            k.clone(),
                            label,
                            p.get("available").and_then(|x| x.as_bool()).unwrap_or(true),
                            p.get("priority").and_then(|x| x.as_i64()).unwrap_or(0),
                        )
                    })
                    .collect(),
                _ => vec![],
            };
            profiles.sort_by(|a, b| b.3.cmp(&a.3));
            Card {
                label: prop(c, "device.description").unwrap_or_else(|| s(c, "name")),
                name: s(c, "name"),
                active: s(c, "active_profile"),
                profiles: profiles.into_iter().map(|(a, b, c, _)| (a, b, c)).collect(),
            }
        })
        .collect()
}

fn ports(flag: &str) -> Vec<String> {
    run("pw-link", &[flag])
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn links() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in run("pw-link", &["-l"]).unwrap_or_default().lines() {
        if !line.starts_with(' ') {
            current = line.trim().to_string();
        } else if let Some(target) = line.trim().strip_prefix("|->") {
            out.push((current.clone(), target.trim().to_string()));
        }
    }
    out
}

fn settings() -> Option<BTreeMap<String, String>> {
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

fn last_line(s: Option<String>) -> String {
    s.unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .last()
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn probe() -> Snapshot {
    let settings = settings();
    let services = ["pipewire", "pipewire-pulse", "wireplumber"]
        .iter()
        .map(|s| {
            let ok = run("systemctl", &["--user", "is-active", s])
                .map(|o| o.trim() == "active")
                .unwrap_or(false);
            (s.to_string(), ok)
        })
        .collect();
    Snapshot {
        ok: settings.is_some(),
        version: last_line(run("pipewire", &["--version"])),
        wp_version: last_line(run("wireplumber", &["--version"])),
        services,
        settings: settings.unwrap_or_default(),
        sinks: devices("sinks"),
        sources: devices("sources"),
        default_sink: run("pactl", &["get-default-sink"]).unwrap_or_default().trim().into(),
        default_source: run("pactl", &["get-default-source"]).unwrap_or_default().trim().into(),
        playback: streams("sink-inputs", "sink"),
        recording: streams("source-outputs", "source"),
        cards: cards(),
        out_ports: ports("-o"),
        in_ports: ports("-i"),
        links: links(),
        config_saved: config_path().map(|p| p.exists()).unwrap_or(false),
    }
}

/// Live load per node, from two passes of pw-top (takes about a second).
pub fn top() -> Vec<TopRow> {
    let out = run_t("pw-top", &["-b", "-n", "2"], 6).unwrap_or_default();
    let block: Vec<&str> = out
        .lines()
        .rev()
        .take_while(|l| !l.trim_start().starts_with("S ") || !l.contains("QUANT"))
        .collect();
    let mut rows: Vec<TopRow> = block
        .into_iter()
        .rev()
        .filter_map(|l| {
            let t: Vec<&str> = l.split_whitespace().collect();
            if t.len() < 10 || t[1].parse::<u64>().is_err() {
                return None;
            }
            let mut i = 9;
            // Optional "FORMAT CHANNELS RATE" columns.
            if t.len() > i + 2
                && t[i].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && t[i + 1].parse::<u32>().is_ok()
                && t[i + 2].parse::<u32>().is_ok()
            {
                i += 3;
            }
            let follower = t.get(i) == Some(&"+");
            if follower {
                i += 1;
            }
            Some(TopRow {
                state: t[0].into(),
                id: t[1].into(),
                quantum: t[2].into(),
                rate: t[3].into(),
                wait: t[4].into(),
                busy: t[5].into(),
                errors: t[8].parse().unwrap_or(0),
                name: t.get(i..).map(|r| r.join(" ")).unwrap_or_default(),
                follower,
            })
        })
        .collect();
    rows.retain(|r| r.state == "R" || r.errors > 0);
    rows
}

fn set_meta(key: &str, value: u32) -> Result<(), String> {
    let v = value.to_string();
    run("pw-metadata", &["-n", "settings", "0", key, &v])
        .map(|_| ())
        .ok_or_else(|| format!("O PipeWire não aceitou {key} = {v}."))
}

pub fn force_quantum(q: u32) -> Result<(), String> {
    set_meta("clock.force-quantum", q)
}
pub fn force_rate(r: u32) -> Result<(), String> {
    set_meta("clock.force-rate", r)
}

pub fn set_volume(kind: &str, target: &str, pct: f32) {
    let v = format!("{}%", pct.round() as i32);
    let _ = run("pactl", &[&format!("set-{kind}-volume"), target, &v]);
}
pub fn set_mute(kind: &str, target: &str, mute: bool) {
    let _ = run("pactl", &[&format!("set-{kind}-mute"), target, if mute { "1" } else { "0" }]);
}
pub fn set_default(kind: &str, name: &str) {
    let _ = run("pactl", &[&format!("set-default-{kind}"), name]);
}
pub fn move_stream(kind: &str, index: u64, device: &str) {
    let _ = run("pactl", &[&format!("move-{kind}"), &index.to_string(), device]);
}
pub fn set_profile(card: &str, profile: &str) {
    let _ = run("pactl", &["set-card-profile", card, profile]);
}
pub fn link(out: &str, inp: &str) -> bool {
    run("pw-link", &[out, inp]).is_some()
}
pub fn unlink(out: &str, inp: &str) -> bool {
    run("pw-link", &["-d", out, inp]).is_some()
}

pub fn parse_rates(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter_map(|t| t.parse().ok())
        .collect()
}

pub fn config_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(std::path::PathBuf::from(home).join(".config/pipewire/pipewire.conf.d/90-painel-pipewire.conf"))
}

#[derive(Clone, Debug)]
pub struct Defaults {
    pub rate: u32,
    pub allowed: Vec<u32>,
    pub quantum: u32,
    pub min_quantum: u32,
    pub max_quantum: u32,
}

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
    allowed.dedup();
    let list: Vec<String> = allowed.iter().map(u32::to_string).collect();
    let text = format!(
        "# Criado pelo Painel PipeWire. Apague este ficheiro para voltar ao normal.\n\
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

pub fn restart() -> Result<(), String> {
    Command::new("systemctl")
        .args(["--user", "restart", "wireplumber", "pipewire", "pipewire-pulse"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
