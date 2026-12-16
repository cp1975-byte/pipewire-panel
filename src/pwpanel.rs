//! "PipeWire" tab: the system's sound server settings in one window.

use crate::system::{self, AudioDev, Defaults, Snapshot};
use crate::{label_cell, row, section, ACCENT, BAD, INK, MUTED, OK};
use eframe::egui::{self, Color32, RichText};
use std::collections::HashMap;

const QUANTA: [u32; 9] = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192];
const RATES: [u32; 6] = [44100, 48000, 88200, 96000, 176400, 192000];

pub struct PwPanel {
    initialised: bool,
    /// Temporary settings (0 = automatic).
    now_quantum: u32,
    now_rate: u32,
    /// Permanent settings editor.
    def: Defaults,
    /// Volumes being changed, until the next reading confirms them.
    vol_edit: HashMap<String, f32>,
    confirm_restart: bool,
}

impl PwPanel {
    pub fn new() -> Self {
        Self {
            initialised: false,
            now_quantum: 0,
            now_rate: 0,
            def: Defaults {
                rate: 48000,
                allowed: vec![48000],
                quantum: 1024,
                min_quantum: 32,
                max_quantum: 2048,
            },
            vol_edit: HashMap::new(),
            confirm_restart: false,
        }
    }

    pub fn on_snapshot(&mut self, snap: &Snapshot) {
        self.vol_edit.clear();
        if self.initialised || !snap.pipewire_found {
            return;
        }
        self.initialised = true;
        self.now_quantum = snap.pw_u32("clock.force-quantum");
        self.now_rate = snap.pw_u32("clock.force-rate");
        let get = |k: &str, d: u32| match snap.pw_u32(k) {
            0 => d,
            v => v,
        };
        let allowed = snap
            .pipewire
            .get("clock.allowed-rates")
            .map(|s| system::parse_rate_list(s))
            .unwrap_or_default();
        self.def = Defaults {
            rate: get("clock.rate", 48000),
            allowed: if allowed.is_empty() { vec![48000] } else { allowed },
            quantum: get("clock.quantum", 1024),
            min_quantum: get("clock.min-quantum", 32),
            max_quantum: get("clock.max-quantum", 2048),
        };
    }

    pub fn show(&mut self, ui: &mut egui::Ui, snap: &Snapshot, message: &mut Option<(String, bool)>) -> bool {
        let mut refresh = false;
        if !snap.pipewire_found {
            section(ui, "PipeWire", |ui| {
                ui.label(RichText::new("O PipeWire não respondeu. Este computador pode estar a usar outro sistema de som.").color(BAD));
            });
            return false;
        }

        // --- Now ---
        let rate = snap.pw_u32("clock.rate");
        let quantum = match snap.pw_u32("clock.force-quantum") {
            0 => snap.pw_u32("clock.quantum"),
            q => q,
        };
        section(ui, "Em uso agora", |ui| {
            row(ui, "Frequência", format!("{rate} Hz"));
            row(
                ui,
                "Buffer",
                format!(
                    "{quantum} amostras  ·  ≈ {} ms",
                    format!("{:.1}", crate::mechanics::latency_ms(quantum, rate)).replace('.', ",")
                ),
            );
            row(
                ui,
                "Limites do buffer",
                format!(
                    "{} a {} amostras",
                    snap.pw_u32("clock.min-quantum"),
                    snap.pw_u32("clock.max-quantum")
                ),
            );
            row(
                ui,
                "Frequências permitidas",
                snap.pipewire.get("clock.allowed-rates").cloned().unwrap_or("—".into()),
            );
        });

        // --- Temporary ---
        section(ui, "Mudar já (até reiniciar o computador)", |ui| {
            ui.horizontal(|ui| {
                label_cell(ui, "Buffer");
                combo(ui, "now_q", &mut self.now_quantum, &QUANTA, "amostras");
            });
            ui.horizontal(|ui| {
                label_cell(ui, "Frequência");
                combo(ui, "now_r", &mut self.now_rate, &RATES, "Hz");
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "Aplicar agora") {
                    let a = system::apply_buffer(self.now_quantum);
                    let b = system::apply_rate(self.now_rate);
                    *message = Some(match (a, b) {
                        (Ok(()), Ok(())) => ("Aplicado. Vale até reiniciar o computador.".into(), true),
                        (Err(e), _) | (_, Err(e)) => (e, false),
                    });
                    refresh = true;
                }
                if ui.button("Automático").clicked() {
                    self.now_quantum = 0;
                    self.now_rate = 0;
                    let _ = system::apply_buffer(0);
                    let _ = system::apply_rate(0);
                    *message = Some(("O sistema volta a escolher sozinho.".into(), true));
                    refresh = true;
                }
            });
            ui.label(
                RichText::new("\"Automático\" deixa cada programa pedir o buffer que precisa, dentro dos limites.")
                    .size(11.0)
                    .color(MUTED),
            );
        });

        // --- Permanent ---
        section(ui, "Guardar como predefinição (permanente)", |ui| {
            ui.horizontal(|ui| {
                label_cell(ui, "Buffer normal");
                combo_fixed(ui, "def_q", &mut self.def.quantum, &QUANTA, "amostras");
            });
            ui.horizontal(|ui| {
                label_cell(ui, "Buffer mínimo");
                combo_fixed(ui, "def_min", &mut self.def.min_quantum, &QUANTA, "amostras");
            });
            ui.horizontal(|ui| {
                label_cell(ui, "Buffer máximo");
                combo_fixed(ui, "def_max", &mut self.def.max_quantum, &QUANTA, "amostras");
            });
            ui.horizontal(|ui| {
                label_cell(ui, "Frequência normal");
                combo_fixed(ui, "def_r", &mut self.def.rate, &RATES, "Hz");
            });
            ui.horizontal_wrapped(|ui| {
                label_cell(ui, "Frequências permitidas");
                for r in RATES {
                    let mut on = self.def.allowed.contains(&r) || r == self.def.rate;
                    let locked = r == self.def.rate;
                    if ui
                        .add_enabled(!locked, egui::Checkbox::new(&mut on, short_rate(r)))
                        .changed()
                    {
                        if on {
                            self.def.allowed.push(r);
                        } else {
                            self.def.allowed.retain(|x| *x != r);
                        }
                    }
                }
            });
            ui.label(
                RichText::new("Com mais do que uma frequência permitida, o sistema muda para a do programa em vez de converter o som.")
                    .size(11.0)
                    .color(MUTED),
            );
            let valid = self.def.min_quantum <= self.def.quantum && self.def.quantum <= self.def.max_quantum;
            if !valid {
                ui.label(RichText::new("O buffer normal tem de ficar entre o mínimo e o máximo.").color(BAD));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(valid, egui::Button::new(RichText::new("Guardar").color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                    *message = Some(match system::save_defaults(&self.def) {
                        Ok(()) => ("Guardado. Reinicie o PipeWire (ou o computador) para entrar em vigor.".into(), true),
                        Err(e) => (format!("Não foi possível guardar: {e}"), false),
                    });
                    refresh = true;
                }
                if ui.add_enabled(snap.config_saved, egui::Button::new("Apagar o que guardei")).clicked() {
                    *message = Some(match system::delete_defaults() {
                        Ok(()) => ("Apagado. Depois de reiniciar o PipeWire volta tudo ao normal.".into(), true),
                        Err(e) => (e, false),
                    });
                    refresh = true;
                }
                if ui.button("Reiniciar o PipeWire").clicked() {
                    self.confirm_restart = true;
                }
            });
            row(
                ui,
                "Estado",
                if snap.config_saved {
                    RichText::new("há definições guardadas por este painel").color(OK)
                } else {
                    RichText::new("sem definições guardadas (valores de fábrica)").color(MUTED)
                },
            );
            if self.confirm_restart {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xFF, 0xF4, 0xE8))
                    .corner_radius(6)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.label(RichText::new("O som pára durante um instante e os aparelhos MAIN, DRY e SUB criados no outro separador desaparecem. Continuar?").color(INK));
                        ui.horizontal(|ui| {
                            if ui.button("Sim, reiniciar").clicked() {
                                self.confirm_restart = false;
                                *message = Some(match system::restart_pipewire() {
                                    Ok(()) => ("A reiniciar o PipeWire…".into(), true),
                                    Err(e) => (e, false),
                                });
                                refresh = true;
                            }
                            if ui.button("Cancelar").clicked() {
                                self.confirm_restart = false;
                            }
                        });
                    });
            }
        });

        // --- Devices ---
        section(ui, "Saídas de som", |ui| {
            refresh |= self.devices(ui, "sink", &snap.sinks, &snap.default_sink);
        });
        section(ui, "Entradas de som", |ui| {
            refresh |= self.devices(ui, "source", &snap.sources, &snap.default_source);
        });
        refresh
    }

    fn devices(&mut self, ui: &mut egui::Ui, kind: &str, list: &[AudioDev], default: &str) -> bool {
        let mut changed = false;
        if list.is_empty() {
            ui.label(RichText::new("Nenhum aparelho encontrado.").color(MUTED));
        }
        for d in list {
            ui.horizontal(|ui| {
                let is_default = d.name == default;
                if ui
                    .radio(is_default, "")
                    .on_hover_text("Usar como predefinido")
                    .clicked()
                    && !is_default
                {
                    system::set_default(kind, &d.name);
                    changed = true;
                }
                let title = RichText::new(&d.description).color(INK);
                ui.label(if is_default { title.strong() } else { title });
                if d.state == "RUNNING" {
                    ui.label(RichText::new("em uso").size(11.0).color(OK));
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                let mut mute = d.mute;
                if ui.checkbox(&mut mute, "Sem som").changed() {
                    system::set_mute(kind, &d.name, mute);
                    changed = true;
                }
                let mut v = *self.vol_edit.get(&d.name).unwrap_or(&d.volume);
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=150.0).suffix(" %").fixed_decimals(0));
                if r.changed() {
                    self.vol_edit.insert(d.name.clone(), v);
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    system::set_volume(kind, &d.name, v);
                    changed = true;
                }
            });
            ui.add_space(4.0);
        }
        changed
    }
}

/// 44100 -> "44,1k", 48000 -> "48k".
fn short_rate(r: u32) -> String {
    if r % 1000 == 0 {
        format!("{}k", r / 1000)
    } else {
        format!("{},{}k", r / 1000, (r % 1000) / 100)
    }
}

fn accent_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT))
        .clicked()
}

/// Choice list with an "Automático" (0) entry.
fn combo(ui: &mut egui::Ui, id: &str, value: &mut u32, options: &[u32], unit: &str) {
    let text = if *value == 0 { "Automático".to_string() } else { format!("{value} {unit}") };
    egui::ComboBox::from_id_salt(id).selected_text(text).width(150.0).show_ui(ui, |ui| {
        ui.selectable_value(value, 0, "Automático");
        for o in options {
            ui.selectable_value(value, *o, format!("{o} {unit}"));
        }
    });
}

fn combo_fixed(ui: &mut egui::Ui, id: &str, value: &mut u32, options: &[u32], unit: &str) {
    egui::ComboBox::from_id_salt(id).selected_text(format!("{value} {unit}")).width(150.0).show_ui(ui, |ui| {
        for o in options {
            ui.selectable_value(value, *o, format!("{o} {unit}"));
        }
    });
}
