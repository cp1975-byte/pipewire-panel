//! PipeWire Panel — a window for the PipeWire sound server itself.

mod pw;

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, Vec2};
use pw::{Defaults, Snapshot, TopRow};
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const ACCENT: Color32 = Color32::from_rgb(0x1C, 0x7C, 0x9C);
const BG: Color32 = Color32::from_rgb(0xF3, 0xF5, 0xF7);
const INK: Color32 = Color32::from_rgb(0x1F, 0x25, 0x2E);
const MUTED: Color32 = Color32::from_rgb(0x66, 0x6F, 0x7A);
const OK: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
const BAD: Color32 = Color32::from_rgb(0xC8, 0x3A, 0x3A);
const WARN: Color32 = Color32::from_rgb(0xD0, 0x8A, 0x10);

const QUANTA: [u32; 9] = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192];
const RATES: [u32; 6] = [44100, 48000, 88200, 96000, 176400, 192000];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Devices,
    Apps,
    Connections,
    Performance,
}

struct App {
    snap: Snapshot,
    loading: Option<Receiver<Snapshot>>,
    last_probe: Instant,
    top: Vec<TopRow>,
    top_loading: Option<Receiver<Vec<TopRow>>>,
    last_top: Option<Instant>,
    tab: Tab,
    msg: Option<(String, bool)>,
    now_q: u32,
    now_r: u32,
    def: Defaults,
    init: bool,
    confirm_restart: bool,
    vol_edit: HashMap<String, f32>,
    link_out_node: String,
    link_in_node: String,
    link_out_port: String,
    link_in_port: String,
    frame: u32,
    shot: Option<String>,
    shot_sent: bool,
}

impl App {
    fn new(shot: Option<String>, tab: Tab) -> Self {
        let mut a = Self {
            snap: pw::probe(),
            loading: None,
            last_probe: Instant::now(),
            top: vec![],
            top_loading: None,
            last_top: None,
            tab,
            msg: None,
            now_q: 0,
            now_r: 0,
            def: Defaults { rate: 48000, allowed: vec![48000], quantum: 1024, min_quantum: 32, max_quantum: 2048 },
            init: false,
            confirm_restart: false,
            vol_edit: HashMap::new(),
            link_out_node: String::new(),
            link_in_node: String::new(),
            link_out_port: String::new(),
            link_in_port: String::new(),
            frame: 0,
            shot,
            shot_sent: false,
        };
        if tab == Tab::Performance {
            a.top = pw::top();
            a.last_top = Some(Instant::now());
        }
        a.after_probe();
        a
    }

    fn after_probe(&mut self) {
        self.vol_edit.clear();
        // Forget choices that belong to a device that was unplugged.
        let (outs, ins) = (&self.snap.out_ports, &self.snap.in_ports);
        forget_if_gone(&mut self.link_out_node, outs, true);
        forget_if_gone(&mut self.link_in_node, ins, true);
        forget_if_gone(&mut self.link_out_port, outs, false);
        forget_if_gone(&mut self.link_in_port, ins, false);
        if self.init || !self.snap.ok {
            return;
        }
        self.init = true;
        let s = &self.snap;
        self.now_q = s.num("clock.force-quantum");
        self.now_r = s.num("clock.force-rate");
        let or = |v: u32, d: u32| if v == 0 { d } else { v };
        let allowed = s.settings.get("clock.allowed-rates").map(|x| pw::parse_rates(x)).unwrap_or_default();
        self.def = Defaults {
            rate: or(s.num("clock.rate"), 48000),
            allowed: if allowed.is_empty() { vec![48000] } else { allowed },
            quantum: or(s.num("clock.quantum"), 1024),
            min_quantum: or(s.num("clock.min-quantum"), 32),
            max_quantum: or(s.num("clock.max-quantum"), 2048),
        };
    }

    fn refresh(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(pw::probe());
        });
        self.loading = Some(rx);
        self.last_probe = Instant::now();
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.loading {
            if let Ok(s) = rx.try_recv() {
                self.snap = s;
                self.loading = None;
                self.after_probe();
            }
        }
        if let Some(rx) = &self.top_loading {
            if let Ok(t) = rx.try_recv() {
                self.top = t;
                self.top_loading = None;
            }
        }
        let live = self.shot.is_none();
        if live && self.last_probe.elapsed() > Duration::from_secs(3) {
            self.refresh();
        }
        if live
            && self.tab == Tab::Performance
            && self.top_loading.is_none()
            && self.last_top.is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(pw::top());
            });
            self.top_loading = Some(rx);
            self.last_top = Some(Instant::now());
        }
    }

    fn say(&mut self, r: Result<(), String>, ok: &str) {
        self.msg = Some(match r {
            Ok(()) => (ok.to_string(), true),
            Err(e) => (e, false),
        });
        self.refresh();
    }
}

// ---------- small building blocks ----------

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0_f32, Color32::from_gray(222)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(14.0).color(INK));
            ui.add_space(6.0);
            add(ui);
        });
    ui.add_space(8.0);
}

fn key(ui: &mut egui::Ui, label: &str) {
    ui.allocate_ui_with_layout(Vec2::new(180.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(180.0);
        ui.label(RichText::new(label).color(MUTED));
    });
}

fn kv(ui: &mut egui::Ui, label: &str, value: impl Into<RichText>) {
    ui.horizontal(|ui| {
        key(ui, label);
        ui.label(value.into().color(INK));
    });
}

fn dot(ui: &mut egui::Ui, col: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, col);
}

fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT))
        .clicked()
}

fn ms(samples: u32, rate: u32) -> String {
    if rate == 0 {
        return "—".into();
    }
    format!("{:.1} ms", samples as f32 * 1000.0 / rate as f32)
}

fn short_rate(r: u32) -> String {
    if r % 1000 == 0 {
        format!("{}k", r / 1000)
    } else {
        format!("{}.{}k", r / 1000, (r % 1000) / 100)
    }
}

fn combo_auto(ui: &mut egui::Ui, id: &str, v: &mut u32, opts: &[u32], unit: &str) {
    let t = if *v == 0 { "Automatic".to_string() } else { format!("{v} {unit}") };
    egui::ComboBox::from_id_salt(id).selected_text(t).width(160.0).show_ui(ui, |ui| {
        ui.selectable_value(v, 0, "Automatic");
        for o in opts {
            ui.selectable_value(v, *o, format!("{o} {unit}"));
        }
    });
}

fn combo_fixed(ui: &mut egui::Ui, id: &str, v: &mut u32, opts: &[u32], unit: &str) {
    egui::ComboBox::from_id_salt(id).selected_text(format!("{v} {unit}")).width(160.0).show_ui(ui, |ui| {
        for o in opts {
            ui.selectable_value(v, *o, format!("{o} {unit}"));
        }
    });
}

fn combo_text(ui: &mut egui::Ui, id: &str, v: &mut String, opts: &[String], width: f32) -> bool {
    let before = v.clone();
    let shown = if v.is_empty() { "— choose —".to_string() } else { v.clone() };
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).show_ui(ui, |ui| {
        for o in opts {
            ui.selectable_value(v, o.clone(), o);
        }
    });
    *v != before
}

fn node_of(port: &str) -> &str {
    port.rsplit_once(':').map(|(n, _)| n).unwrap_or(port)
}

/// Clear a chosen node or port when none of the current ports matches it.
fn forget_if_gone(choice: &mut String, ports: &[String], is_node: bool) {
    let there = ports
        .iter()
        .any(|p| if is_node { node_of(p) == choice } else { p == choice });
    if !there {
        choice.clear();
    }
}

// ---------- tabs ----------

impl App {
    fn tab_general(&mut self, ui: &mut egui::Ui) {
        let s = self.snap.clone();
        card(ui, "Sound server", |ui| {
            for (name, up) in &s.services {
                ui.horizontal(|ui| {
                    key(ui, name);
                    dot(ui, if *up { OK } else { BAD });
                    ui.label(RichText::new(if *up { "running" } else { "stopped" }).color(if *up { OK } else { BAD }));
                });
            }
            if !s.version.is_empty() {
                kv(ui, "PipeWire version", s.version.replace("Linked with ", ""));
            }
            if !s.wp_version.is_empty() {
                kv(ui, "WirePlumber version", s.wp_version.replace("Linked with ", ""));
            }
            ui.add_space(4.0);
            if ui.button("Restart PipeWire").clicked() {
                self.confirm_restart = true;
            }
            if self.confirm_restart {
                egui::Frame::new().fill(Color32::from_rgb(0xFF, 0xF4, 0xE5)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                    ui.label(RichText::new("Sound stops for a moment and connections made by hand are lost. Continue?").color(INK));
                    ui.horizontal(|ui| {
                        if ui.button("Yes, restart").clicked() {
                            self.confirm_restart = false;
                            let r = pw::restart();
                            self.say(r, "Restarting PipeWire…");
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_restart = false;
                        }
                    });
                });
            }
        });

        let rate = s.num("clock.rate");
        let q = match s.num("clock.force-quantum") {
            0 => s.num("clock.quantum"),
            v => v,
        };
        card(ui, "In use now", |ui| {
            kv(ui, "Sample rate", format!("{rate} Hz"));
            ui.horizontal(|ui| {
                key(ui, "Buffer");
                ui.label(RichText::new(format!("{q} samples")).color(INK));
                ui.label(RichText::new(format!("≈ {}", ms(q, rate))).color(ACCENT).strong());
            });
            kv(ui, "Buffer limits", format!("{} to {} samples", s.num("clock.min-quantum"), s.num("clock.max-quantum")));
            kv(ui, "Allowed sample rates", s.settings.get("clock.allowed-rates").cloned().unwrap_or("—".into()));
            let fq = s.num("clock.force-quantum");
            let fr = s.num("clock.force-rate");
            if fq > 0 || fr > 0 {
                kv(ui, "Set by hand", RichText::new(format!(
                    "{}{}",
                    if fq > 0 { format!("buffer {fq} ") } else { String::new() },
                    if fr > 0 { format!("sample rate {fr} Hz") } else { String::new() }
                )).color(WARN));
            }
        });

        card(ui, "Change now (until the computer restarts)", |ui| {
            ui.horizontal(|ui| {
                key(ui, "Buffer");
                combo_auto(ui, "nq", &mut self.now_q, &QUANTA, "samples");
                if self.now_q > 0 {
                    ui.label(RichText::new(format!("≈ {}", ms(self.now_q, if self.now_r > 0 { self.now_r } else { rate }))).color(MUTED));
                }
            });
            ui.horizontal(|ui| {
                key(ui, "Sample rate");
                combo_auto(ui, "nr", &mut self.now_r, &RATES, "Hz");
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if primary(ui, "Apply now", s.ok) {
                    let r = pw::force_quantum(self.now_q).and(pw::force_rate(self.now_r));
                    self.say(r, "Applied. It lasts until the computer restarts.");
                }
                if ui.add_enabled(s.ok, egui::Button::new("Automatic")).clicked() {
                    self.now_q = 0;
                    self.now_r = 0;
                    let r = pw::force_quantum(0).and(pw::force_rate(0));
                    self.say(r, "PipeWire chooses by itself again.");
                }
            });
            ui.label(RichText::new("\"Automatic\" lets each app ask for the buffer it needs, within the limits.").size(11.0).color(MUTED));
        });

        card(ui, "Permanent defaults", |ui| {
            ui.horizontal(|ui| { key(ui, "Normal buffer"); combo_fixed(ui, "dq", &mut self.def.quantum, &QUANTA, "samples"); });
            ui.horizontal(|ui| { key(ui, "Smallest buffer"); combo_fixed(ui, "dmin", &mut self.def.min_quantum, &QUANTA, "samples"); });
            ui.horizontal(|ui| { key(ui, "Largest buffer"); combo_fixed(ui, "dmax", &mut self.def.max_quantum, &QUANTA, "samples"); });
            ui.horizontal(|ui| { key(ui, "Normal sample rate"); combo_fixed(ui, "dr", &mut self.def.rate, &RATES, "Hz"); });
            ui.horizontal_wrapped(|ui| {
                key(ui, "Allowed sample rates");
                for r in RATES {
                    let locked = r == self.def.rate;
                    let mut on = locked || self.def.allowed.contains(&r);
                    if ui.add_enabled(!locked, egui::Checkbox::new(&mut on, short_rate(r))).changed() {
                        if on { self.def.allowed.push(r) } else { self.def.allowed.retain(|x| *x != r) }
                    }
                }
            });
            ui.label(RichText::new("With several rates allowed, PipeWire switches to the app's rate instead of converting the sound.").size(11.0).color(MUTED));
            let valid = self.def.min_quantum <= self.def.quantum && self.def.quantum <= self.def.max_quantum;
            if !valid {
                ui.label(RichText::new("The normal buffer must be between the smallest and the largest.").color(BAD));
            }
            ui.horizontal(|ui| {
                if primary(ui, "Save", valid) {
                    let r = pw::save_defaults(&self.def);
                    self.say(r, "Saved. It takes effect after PipeWire restarts.");
                }
                if ui.add_enabled(s.config_saved, egui::Button::new("Delete saved defaults")).clicked() {
                    let r = pw::delete_defaults();
                    self.say(r, "Deleted. The original values return after PipeWire restarts.");
                }
            });
            kv(ui, "Status", if s.config_saved {
                RichText::new("defaults saved by this panel").color(OK)
            } else {
                RichText::new("original values").color(MUTED)
            });
        });
    }

    fn device_rows(&mut self, ui: &mut egui::Ui, kind: &str, list: &[pw::Device], default: &str) {
        if list.is_empty() {
            ui.label(RichText::new("None.").color(MUTED));
        }
        for d in list {
            ui.horizontal(|ui| {
                let is_def = d.name == default;
                if ui.radio(is_def, "").on_hover_text("Use as default").clicked() && !is_def {
                    pw::set_default(kind, &d.name);
                    self.refresh();
                }
                let t = RichText::new(&d.label).color(INK);
                ui.label(if is_def { t.strong() } else { t });
                match d.state.as_str() {
                    "RUNNING" => { ui.label(RichText::new("in use").size(11.0).color(OK)); }
                    "SUSPENDED" => { ui.label(RichText::new("idle").size(11.0).color(MUTED)); }
                    _ => {}
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                let mut m = d.mute;
                if ui.checkbox(&mut m, "Mute").changed() {
                    pw::set_mute(kind, &d.name, m);
                    self.refresh();
                }
                let mut v = *self.vol_edit.get(&d.name).unwrap_or(&d.volume);
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=150.0).suffix(" %").fixed_decimals(0));
                if r.changed() { self.vol_edit.insert(d.name.clone(), v); }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    pw::set_volume(kind, &d.name, v);
                    self.refresh();
                }
                ui.label(RichText::new(&d.format).size(11.0).color(MUTED));
            });
            ui.add_space(4.0);
        }
    }

    fn tab_devices(&mut self, ui: &mut egui::Ui) {
        let s = self.snap.clone();
        card(ui, "Outputs", |ui| self.device_rows(ui, "sink", &s.sinks, &s.default_sink));
        card(ui, "Inputs", |ui| self.device_rows(ui, "source", &s.sources, &s.default_source));
        card(ui, "Sound cards and modes", |ui| {
            for c in &s.cards {
                ui.horizontal(|ui| {
                    key(ui, &c.label);
                    let current = c.profiles.iter().find(|p| p.0 == c.active).map(|p| p.1.clone()).unwrap_or(c.active.clone());
                    egui::ComboBox::from_id_salt(format!("card-{}", c.name)).selected_text(current).width(300.0).show_ui(ui, |ui| {
                        for (name, label, avail) in &c.profiles {
                            let text = if *avail { label.clone() } else { format!("{label} (unavailable)") };
                            if ui.selectable_label(*name == c.active, text).clicked() && *name != c.active {
                                pw::set_profile(&c.name, name);
                                self.refresh();
                            }
                        }
                    });
                });
            }
        });
    }

    fn stream_rows(&mut self, ui: &mut egui::Ui, kind: &str, move_kind: &str, list: &[pw::Stream], devs: &[pw::Device]) {
        if list.is_empty() {
            ui.label(RichText::new("No apps right now.").color(MUTED));
        }
        for st in list {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&st.app).strong().color(INK));
                if !st.media.is_empty() {
                    let mut m = st.media.clone();
                    if m.chars().count() > 48 { m = m.chars().take(47).collect::<String>() + "…"; }
                    ui.label(RichText::new(m).color(MUTED));
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                let id = st.index.to_string();
                let vkey = format!("{kind}-{id}");
                let mut m = st.mute;
                if ui.checkbox(&mut m, "Mute").changed() {
                    pw::set_mute(kind, &id, m);
                    self.refresh();
                }
                let mut v = *self.vol_edit.get(&vkey).unwrap_or(&st.volume);
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=150.0).suffix(" %").fixed_decimals(0));
                if r.changed() { self.vol_edit.insert(vkey.clone(), v); }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    pw::set_volume(kind, &id, v);
                    self.refresh();
                }
                let current = devs.iter().find(|d| d.index == st.device).map(|d| d.label.clone()).unwrap_or("—".into());
                egui::ComboBox::from_id_salt(format!("mv-{vkey}")).selected_text(current).width(200.0).show_ui(ui, |ui| {
                    for d in devs {
                        if ui.selectable_label(d.index == st.device, &d.label).clicked() && d.index != st.device {
                            pw::move_stream(move_kind, st.index, &d.name);
                            self.refresh();
                        }
                    }
                });
            });
            ui.add_space(6.0);
        }
    }

    fn tab_apps(&mut self, ui: &mut egui::Ui) {
        let s = self.snap.clone();
        card(ui, "Playing", |ui| self.stream_rows(ui, "sink-input", "sink-input", &s.playback, &s.sinks));
        card(ui, "Recording", |ui| self.stream_rows(ui, "source-output", "source-output", &s.recording, &s.sources));
    }

    fn tab_connections(&mut self, ui: &mut egui::Ui) {
        let s = self.snap.clone();
        let mut out_nodes: Vec<String> = s.out_ports.iter().map(|p| node_of(p).to_string()).collect();
        out_nodes.dedup();
        let mut in_nodes: Vec<String> = s.in_ports.iter().map(|p| node_of(p).to_string()).collect();
        in_nodes.dedup();
        card(ui, "New connection", |ui| {
            ui.horizontal(|ui| {
                key(ui, "From (output)");
                if combo_text(ui, "lon", &mut self.link_out_node, &out_nodes, 330.0) { self.link_out_port.clear(); }
            });
            ui.horizontal(|ui| {
                key(ui, "To (input)");
                if combo_text(ui, "lin", &mut self.link_in_node, &in_nodes, 330.0) { self.link_in_port.clear(); }
            });
            let outs: Vec<String> = s.out_ports.iter().filter(|p| node_of(p) == self.link_out_node).cloned().collect();
            let ins: Vec<String> = s.in_ports.iter().filter(|p| node_of(p) == self.link_in_node).cloned().collect();
            let ready = !outs.is_empty() && !ins.is_empty();
            ui.horizontal(|ui| {
                if primary(ui, "Connect channel by channel", ready) {
                    let n = outs.iter().zip(ins.iter()).filter(|(o, i)| pw::link(o, i)).count();
                    self.msg = Some((format!("Connections made: {n}"), n > 0));
                    self.refresh();
                }
                ui.label(RichText::new("1st channel to 1st, 2nd to 2nd…").size(11.0).color(MUTED));
            });
            ui.collapsing("Connect a single channel", |ui| {
                ui.horizontal(|ui| { key(ui, "Output channel"); combo_text(ui, "lop", &mut self.link_out_port, &outs, 330.0); });
                ui.horizontal(|ui| { key(ui, "Input channel"); combo_text(ui, "lip", &mut self.link_in_port, &ins, 330.0); });
                if primary(ui, "Connect", !self.link_out_port.is_empty() && !self.link_in_port.is_empty()) {
                    let ok = pw::link(&self.link_out_port, &self.link_in_port);
                    self.msg = Some((if ok { "Connected.".into() } else { "Could not connect (they may already be connected).".into() }, ok));
                    self.refresh();
                }
            });
        });

        let mut groups: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
        for (o, i) in &s.links {
            groups.entry((node_of(o).to_string(), node_of(i).to_string())).or_default().push((o.clone(), i.clone()));
        }
        card(ui, &format!("Current connections ({})", s.links.len()), |ui| {
            if groups.is_empty() {
                ui.label(RichText::new("No connections.").color(MUTED));
            }
            for ((from, to), pairs) in &groups {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(from).color(INK).strong());
                    ui.label(RichText::new("→").monospace().color(ACCENT).strong());
                    ui.label(RichText::new(to).color(INK).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Disconnect all").clicked() {
                            for (o, i) in pairs { pw::unlink(o, i); }
                            self.refresh();
                        }
                    });
                });
                for (o, i) in pairs {
                    ui.horizontal(|ui| {
                        ui.add_space(18.0);
                        let a = o.rsplit_once(':').map(|x| x.1).unwrap_or(o);
                        let b = i.rsplit_once(':').map(|x| x.1).unwrap_or(i);
                        ui.label(RichText::new(format!("{a}  →  {b}")).monospace().size(12.0).color(MUTED));
                        if ui.small_button("disconnect").on_hover_text("Disconnect this channel").clicked() {
                            pw::unlink(o, i);
                            self.refresh();
                        }
                    });
                }
                ui.add_space(4.0);
            }
        });
    }

    fn tab_performance(&mut self, ui: &mut egui::Ui) {
        let s = self.snap.clone();
        let rate = s.num("clock.rate");
        card(ui, "Live load", |ui| {
            ui.label(RichText::new("Only active items are shown. \"Errors\" are sound dropouts (xruns): if they rise, use a larger buffer.").size(11.0).color(MUTED));
            ui.add_space(4.0);
            if self.top.is_empty() {
                ui.label(RichText::new(if self.top_loading.is_some() || self.last_top.is_none() { "Measuring…" } else { "Nothing is playing right now." }).color(MUTED));
                return;
            }
            egui::Grid::new("top").striped(true).num_columns(6).spacing([16.0, 4.0]).show(ui, |ui| {
                for h in ["Name", "Buffer", "Sample rate", "Wait", "Busy", "Errors"] {
                    ui.label(RichText::new(h).color(MUTED).strong());
                }
                ui.end_row();
                for r in &self.top {
                    let name = if r.follower { format!("    · {}", r.name) } else { r.name.clone() };
                    ui.label(RichText::new(name).color(INK));
                    ui.label(if r.quantum == "0" { "—".into() } else { r.quantum.clone() });
                    ui.label(if r.rate == "0" { "—".into() } else { r.rate.clone() });
                    ui.label(&r.wait);
                    ui.label(&r.busy);
                    ui.label(RichText::new(r.errors.to_string()).color(if r.errors > 0 { BAD } else { OK }).strong());
                    ui.end_row();
                }
            });
        });
        let q = match s.num("clock.force-quantum") { 0 => s.num("clock.quantum"), v => v };
        card(ui, "System latency", |ui| {
            kv(ui, "Buffer × sample rate", format!("{q} samples at {rate} Hz"));
            kv(ui, "Latency of one buffer", RichText::new(ms(q, rate)).color(ACCENT).strong());
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.frame += 1;
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("head")
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x16, 0x1B, 0x22)).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Simple wave mark.
                    let (r, _) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, 7.0, ACCENT);
                    let pts: Vec<egui::Pos2> = (0..=20).map(|i| {
                        let t = i as f32 / 20.0;
                        egui::pos2(r.left() + 5.0 + t * 20.0, r.center().y - (t * std::f32::consts::TAU * 1.5).sin() * 7.0)
                    }).collect();
                    p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, Color32::WHITE)));
                    ui.vertical(|ui| {
                        ui.label(RichText::new("PipeWire Panel").size(20.0).strong().color(Color32::WHITE));
                        ui.label(RichText::new("Linux's sound server, all in one place").size(12.0).color(Color32::from_gray(170)));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let up = self.snap.ok;
                        egui::Frame::new().fill(Color32::from_rgb(0x24, 0x2A, 0x33)).corner_radius(12).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                dot(ui, if up { OK } else { BAD });
                                let rate = self.snap.num("clock.rate");
                                let q = match self.snap.num("clock.force-quantum") { 0 => self.snap.num("clock.quantum"), v => v };
                                let t = if up { format!("{q} / {rate} Hz") } else { "no answer".into() };
                                ui.label(RichText::new(t).color(Color32::from_gray(220)).strong());
                            });
                        });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (t, name) in [
                        (Tab::General, "General"),
                        (Tab::Devices, "Devices"),
                        (Tab::Apps, "Apps"),
                        (Tab::Connections, "Connections"),
                        (Tab::Performance, "Performance"),
                    ] {
                        let on = self.tab == t;
                        let txt = RichText::new(name).size(14.0).color(if on { Color32::WHITE } else { Color32::from_gray(160) });
                        let b = egui::Button::new(if on { txt.strong() } else { txt })
                            .fill(if on { ACCENT } else { Color32::from_rgb(0x24, 0x2A, 0x33) })
                            .corner_radius(CornerRadius::same(6));
                        if ui.add(b).clicked() {
                            self.tab = t;
                        }
                    }
                });
            });

        egui::TopBottomPanel::bottom("foot")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ctx, |ui| {
                if let Some((m, good)) = &self.msg {
                    ui.label(RichText::new(m).size(12.0).color(if *good { OK } else { BAD }));
                }
                ui.horizontal(|ui| {
                    if ui.button("Refresh").clicked() {
                        self.refresh();
                    }
                    ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).size(11.0).color(MUTED));
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if !self.snap.ok {
                        card(ui, "PipeWire is not answering", |ui| {
                            ui.label(RichText::new("Try restarting it from the General tab, or restart the computer. The PipeWire command-line tools must be installed.").color(BAD));
                        });
                    }
                    match self.tab {
                        Tab::General => self.tab_general(ui),
                        Tab::Devices => self.tab_devices(ui),
                        Tab::Apps => self.tab_apps(ui),
                        Tab::Connections => self.tab_connections(ui),
                        Tab::Performance => self.tab_performance(ui),
                    }
                });
            });

        if let Some(path) = self.shot.clone() {
            ctx.request_repaint();
            if self.frame >= 120 && !self.shot_sent {
                self.shot_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let img = ctx.input(|i| i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            }));
            if let Some(img) = img {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(d) = std::path::Path::new(&path).parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                    eprintln!("could not save screenshot: {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("pipewire-panel {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "PipeWire Panel: a window for the PipeWire sound server\n\n\
             Usage: pipewire-panel [OPTIONS]\n\n  \
             --tab <general|devices|apps|connections|performance>  open on this tab\n  \
             --screenshot <file.png>  save a picture of the window and exit\n  \
             --version                print the version"
        );
        return Ok(());
    }
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let shot = arg("--screenshot");
    let tab = match arg("--tab").as_deref() {
        Some("devices") => Tab::Devices,
        Some("apps") => Tab::Apps,
        Some("connections") => Tab::Connections,
        Some("performance") => Tab::Performance,
        _ => Tab::General,
    };
    let mut vp = egui::ViewportBuilder::default()
        .with_title("PipeWire Panel")
        .with_app_id("pipewire-panel")
        .with_inner_size([680.0, 860.0])
        .with_min_inner_size([520.0, 480.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/pipewire-panel.png")) {
        vp = vp.with_icon(icon);
    }
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(target_os = "windows")]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    eframe::run_native(
        "pipewire-panel",
        eframe::NativeOptions { viewport: vp, ..Default::default() },
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(App::new(shot, tab)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplugged_device_is_forgotten() {
        let with = vec!["usb-card:capture_FL".to_string(), "builtin:capture_FL".to_string()];
        let without = vec!["builtin:capture_FL".to_string()];
        let mut node = "usb-card".to_string();
        let mut port = "usb-card:capture_FL".to_string();
        forget_if_gone(&mut node, &with, true);
        forget_if_gone(&mut port, &with, false);
        assert_eq!((node.as_str(), port.as_str()), ("usb-card", "usb-card:capture_FL"));
        forget_if_gone(&mut node, &without, true);
        forget_if_gone(&mut port, &without, false);
        assert!(node.is_empty() && port.is_empty());
    }
}
