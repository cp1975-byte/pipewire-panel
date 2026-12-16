mod mechanics;
mod pwpanel;
mod system;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Vec2,
};
use mechanics::*;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use system::Snapshot;

pub(crate) const ACCENT: Color32 = Color32::from_rgb(0xE0, 0x5A, 0x1C);
const PANEL: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF4);
pub(crate) const INK: Color32 = Color32::from_rgb(0x22, 0x24, 0x28);
pub(crate) const MUTED: Color32 = Color32::from_rgb(0x6B, 0x70, 0x78);
pub(crate) const OK: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
pub(crate) const BAD: Color32 = Color32::from_rgb(0xC8, 0x3A, 0x3A);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Gt1000,
    PipeWire,
    Help,
}

struct App {
    snap: Snapshot,
    loading: Option<Receiver<Snapshot>>,
    last_probe: Instant,
    /// Slider position 0..=9 shown on screen (not yet applied).
    position: usize,
    /// Run the system at the GT-1000's rate.
    match_rate: bool,
    chosen_rate: u32,
    initialised: bool,
    message: Option<(String, bool)>,
    tab: Tab,
    pw: pwpanel::PwPanel,
    frame: u32,
    screenshot: Option<String>,
    screenshot_sent: bool,
}

impl App {
    fn new(screenshot: Option<String>) -> Self {
        let snap = system::probe();
        let mut app = Self {
            snap,
            loading: None,
            last_probe: Instant::now(),
            position: DEFAULT_POSITION,
            match_rate: false,
            chosen_rate: 0,
            initialised: false,
            message: None,
            tab: Tab::Gt1000,
            pw: pwpanel::PwPanel::new(),
            frame: 0,
            screenshot,
            screenshot_sent: false,
        };
        app.sync_from_system();
        app.pw.on_snapshot(&app.snap);
        app
    }

    fn device_rates(&self) -> Vec<u32> {
        let Some(dev) = &self.snap.device else {
            return vec![];
        };
        let mut supported: Vec<u32> = Vec::new();
        for s in [&dev.playback, &dev.capture].into_iter().flatten() {
            for r in &s.rates {
                if !supported.contains(r) {
                    supported.push(*r);
                }
            }
        }
        // Same filtering as the original: list the known rates the unit accepts.
        RATES.iter().copied().filter(|r| supported.contains(r)).collect()
    }

    /// The rate the system's audio actually runs at (or will after "Aplicar").
    fn system_rate(&self) -> u32 {
        if self.match_rate && self.chosen_rate > 0 {
            return self.chosen_rate;
        }
        let forced = self.snap.pw_u32("clock.force-rate");
        if forced > 0 {
            return forced;
        }
        match self.snap.pw_u32("clock.rate") {
            0 => 48000,
            r => r,
        }
    }

    /// Read the current state into the on-screen controls.
    fn sync_from_system(&mut self) {
        let rates = self.device_rates();
        if !rates.contains(&self.chosen_rate) {
            self.chosen_rate = rates.last().copied().unwrap_or(0);
        }
        let forced_rate = self.snap.pw_u32("clock.force-rate");
        self.match_rate = forced_rate > 0 && forced_rate == self.chosen_rate;
        let q = self.snap.pw_u32("clock.force-quantum");
        if q > 0 {
            let table = buffer_table(self.system_rate());
            self.position = table
                .iter()
                .enumerate()
                .rev()
                .min_by_key(|(_, s)| s.abs_diff(q))
                .map(|(i, _)| i)
                .unwrap_or(DEFAULT_POSITION);
        } else {
            self.position = DEFAULT_POSITION;
        }
        self.initialised = true;
    }

    fn start_probe(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(system::probe());
        });
        self.loading = Some(rx);
        self.last_probe = Instant::now();
    }

    fn poll_probe(&mut self) {
        if let Some(rx) = &self.loading {
            if let Ok(s) = rx.try_recv() {
                let had_device = self.snap.device.is_some();
                self.snap = s;
                self.loading = None;
                self.pw.on_snapshot(&self.snap);
                if had_device != self.snap.device.is_some() || !self.initialised {
                    self.sync_from_system();
                }
            }
        }
    }

    fn apply(&mut self) {
        let rate = if self.match_rate { self.chosen_rate } else { 0 };
        let samples = buffer_samples(self.system_rate(), self.position);
        let r1 = system::apply_rate(rate);
        let r2 = system::apply_buffer(samples);
        self.message = Some(match (r1, r2) {
            (Ok(()), Ok(())) => (
                format!(
                    "Aplicado: {} amostras a {} Hz. Fica ativo até reiniciar o computador.",
                    samples,
                    self.system_rate()
                ),
                true,
            ),
            (Err(e), _) | (_, Err(e)) => (e, false),
        });
        self.start_probe();
    }

    fn reset(&mut self) {
        let r1 = system::apply_rate(0);
        let r2 = system::apply_buffer(0);
        self.match_rate = false;
        self.position = DEFAULT_POSITION;
        self.message = Some(match (r1, r2) {
            (Ok(()), Ok(())) => (
                "Predefinições repostas: o sistema volta a escolher o buffer e a frequência."
                    .into(),
                true,
            ),
            (Err(e), _) | (_, Err(e)) => (e, false),
        });
        self.start_probe();
    }

    fn toggle_split(&mut self) {
        if self.snap.split_modules.is_empty() {
            match system::create_split(self.snap.sink.as_deref(), self.snap.source.as_deref()) {
                Ok(n) => {
                    self.message = Some((
                        format!(
                            "Criados {n} aparelhos (MAIN, DRY e SUB). Já os pode escolher nas definições de som."
                        ),
                        true,
                    ))
                }
                Err(e) => self.message = Some((e, false)),
            }
        } else {
            system::remove_split(&self.snap.split_modules);
            self.message = Some(("Aparelhos MAIN, DRY e SUB removidos.".into(), true));
        }
        self.start_probe();
    }
}

pub(crate) fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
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

pub(crate) fn row(ui: &mut egui::Ui, label: &str, value: impl Into<RichText>) {
    ui.horizontal(|ui| {
        label_cell(ui, label);
        ui.label(value.into().color(INK));
    });
}

pub(crate) fn label_cell(ui: &mut egui::Ui, label: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(170.0, 18.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(170.0);
            ui.label(RichText::new(label).color(MUTED));
        },
    );
}

fn status_word(s: &str) -> &'static str {
    match s {
        "Stop" => "Parado",
        "Running" => "Em uso",
        _ => "—",
    }
}

/// Ten-position slider drawn like the original: ticks, a default marker at
/// position 6, "Mín./Máx." labels. Returns true when the position changed.
fn buffer_slider(ui: &mut egui::Ui, position: &mut usize, enabled: bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click_and_drag());
    let left = rect.left() + 16.0;
    let right = rect.right() - 16.0;
    let rail_y = rect.top() + 16.0;
    let step = (right - left) / (BUFFER_POSITIONS - 1) as f32;
    let mut changed = false;
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(p) = resp.interact_pointer_pos() {
            let idx = ((p.x - left) / step).round().clamp(0.0, (BUFFER_POSITIONS - 1) as f32) as usize;
            if idx != *position {
                *position = idx;
                changed = true;
            }
        }
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let x_at = |i: usize| left + step * i as f32;
    p.rect_filled(
        egui::Rect::from_min_max(egui::pos2(left, rail_y - 3.0), egui::pos2(right, rail_y + 3.0)),
        3.0,
        Color32::from_gray(225),
    );
    let fill_col = if enabled { ACCENT } else { Color32::from_gray(170) };
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(left, rail_y - 3.0),
            egui::pos2(x_at(*position), rail_y + 3.0),
        ),
        3.0,
        fill_col,
    );
    for i in 0..BUFFER_POSITIONS {
        let x = x_at(i);
        p.line_segment(
            [egui::pos2(x, rail_y + 9.0), egui::pos2(x, rail_y + 15.0)],
            Stroke::new(1.0_f32, Color32::from_gray(150)),
        );
    }
    // Default marker under the sixth tick.
    let dx = x_at(DEFAULT_POSITION);
    p.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(dx, rail_y + 18.0),
            egui::pos2(dx - 5.0, rail_y + 25.0),
            egui::pos2(dx + 5.0, rail_y + 25.0),
        ],
        MUTED,
        Stroke::NONE,
    ));
    p.text(
        egui::pos2(dx, rail_y + 27.0),
        Align2::CENTER_TOP,
        "predefinido",
        FontId::proportional(11.0),
        MUTED,
    );
    p.text(
        egui::pos2(left, rail_y + 27.0),
        Align2::LEFT_TOP,
        "Mín.",
        FontId::proportional(11.0),
        MUTED,
    );
    p.text(
        egui::pos2(right, rail_y + 27.0),
        Align2::RIGHT_TOP,
        "Máx.",
        FontId::proportional(11.0),
        MUTED,
    );
    let hx = x_at(*position);
    p.circle(egui::pos2(hx, rail_y), 9.0, Color32::WHITE, Stroke::new(2.0_f32, fill_col));
    changed
}

const HELP: &[(&str, &str)] = &[
    (
        "Não preciso de instalar nenhum controlador?",
        "Não. O Linux já traz o controlador USB de áudio e MIDI que o GT-1000 usa. Este painel só junta as definições que no Windows estavam no painel do controlador.",
    ),
    (
        "Onde escolho o GT-1000 para tocar ou gravar?",
        "Nas Definições de Som do Linux Mint, ou na própria aplicação (por exemplo um programa de gravação). Se criar os aparelhos MAIN, DRY e SUB aqui, eles aparecem com esses nomes.",
    ),
    (
        "O som estala ou corta",
        "Mova o buffer para a direita (mais amostras) e carregue em Aplicar. Um buffer maior dá mais estabilidade mas mais atraso.",
    ),
    (
        "Quero o menor atraso possível",
        "Ative \"Pôr o sistema à frequência do GT-1000\" e escolha um buffer mais pequeno. Se começar a estalar, suba uma posição.",
    ),
    (
        "O GT-1000 aparece como \"Não encontrado\"",
        "Confirme que o cabo USB está ligado e o GT-1000 está ligado. Desligue e volte a ligar o aparelho e carregue em Atualizar.",
    ),
    (
        "Ouço o som duas vezes ou há microfonia",
        "Desligue a monitorização na aplicação que está a usar, para o som da guitarra não voltar a sair pelo computador.",
    ),
    (
        "Para que serve o botão Tocar?",
        "Toca um apito curto e baixo em dois dos seis canais. Assim confirma por que saída do GT-1000 sai cada par (MAIN, DRY ou SUB). Baixe o volume do amplificador antes de experimentar.",
    ),
    (
        "As alterações desapareceram",
        "As definições deste painel valem até reiniciar o computador. Abra o painel e carregue em Aplicar outra vez.",
    ),
];

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        self.poll_probe();
        if self.screenshot.is_none() && self.last_probe.elapsed() > Duration::from_secs(4) {
            self.start_probe();
        }
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x1E, 0x20, 0x24))
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 30.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, ACCENT);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("GT-1000").size(20.0).strong().color(Color32::WHITE));
                        ui.label(
                            RichText::new("Painel de som para Linux")
                                .size(12.0)
                                .color(Color32::from_gray(180)),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (txt, col) = if self.snap.device.is_some() {
                            ("Ligado", OK)
                        } else {
                            ("Não encontrado", BAD)
                        };
                        egui::Frame::new()
                            .fill(Color32::from_rgb(0x2B, 0x2E, 0x33))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.5, col);
                                    ui.label(RichText::new(txt).color(col).strong());
                                });
                            });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (t, name) in [
                        (Tab::Gt1000, "GT-1000"),
                        (Tab::PipeWire, "PipeWire"),
                        (Tab::Help, "Ajuda"),
                    ] {
                        let on = self.tab == t;
                        let txt = RichText::new(name).size(14.0).color(if on {
                            Color32::WHITE
                        } else {
                            Color32::from_gray(160)
                        });
                        let b = egui::Button::new(if on { txt.strong() } else { txt })
                            .fill(if on { ACCENT } else { Color32::from_rgb(0x2B, 0x2E, 0x33) })
                            .corner_radius(CornerRadius::same(6));
                        if ui.add(b).clicked() {
                            self.tab = t;
                        }
                    }
                });
            });

        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                if let Some((msg, good)) = &self.message {
                    ui.label(RichText::new(msg).color(if *good { OK } else { BAD }).size(12.0));
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    if ui.button("Atualizar").clicked() {
                        self.start_probe();
                    }
                    ui.label(
                        RichText::new(format!("Versão {}", env!("CARGO_PKG_VERSION")))
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = self.snap.pipewire_found;
                        if self.tab != Tab::Gt1000 {
                            return;
                        }
                        let apply = egui::Button::new(
                            RichText::new("  Aplicar  ").color(Color32::WHITE).strong(),
                        )
                        .fill(ACCENT);
                        if ui.add_enabled(ready, apply).clicked() {
                            self.apply();
                        }
                        if ui.add_enabled(ready, egui::Button::new("Repor")).clicked() {
                            self.reset();
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    match self.tab {
                        Tab::Gt1000 => self.main_view(ui),
                        Tab::Help => self.help_view(ui),
                        Tab::PipeWire => {
                            let snap = self.snap.clone();
                            if self.pw.show(ui, &snap, &mut self.message) {
                                self.start_probe();
                            }
                        }
                    }
                });
            });

        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if self.frame >= 120 && !self.screenshot_sent {
                self.screenshot_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(dir) = std::path::Path::new(&path).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) =
                    image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8)
                {
                    eprintln!("could not save screenshot: {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl App {
    fn main_view(&mut self, ui: &mut egui::Ui) {
        // --- Device ---
        let dev = self.snap.device.clone();
        section(ui, "Aparelho", |ui| match &dev {
            Some(d) => {
                row(ui, "Estado", RichText::new("Reconhecido pelo Linux — pronto a usar").color(OK));
                row(ui, "Placa de som", format!("n.º {} ({})", d.card, d.card_id));
                if !d.long_name.is_empty() {
                    row(ui, "Ligação", d.long_name.clone());
                }
                if let Some(p) = &d.playback {
                    row(
                        ui,
                        "Saída (para o GT-1000)",
                        format!(
                            "{} canais · {}-bit · {}",
                            p.channels,
                            p.bits,
                            status_word(&p.status)
                        ),
                    );
                }
                if let Some(c) = &d.capture {
                    row(
                        ui,
                        "Entrada (do GT-1000)",
                        format!(
                            "{} canais · {}-bit · {}",
                            c.channels,
                            c.bits,
                            status_word(&c.status)
                        ),
                    );
                }
            }
            None => {
                ui.label(
                    RichText::new("O GT-1000 não está ligado ao computador.").color(BAD),
                );
                ui.label(
                    RichText::new("Ligue-o por USB, ligue a energia e carregue em Atualizar.")
                        .color(MUTED),
                );
            }
        });

        // --- Sample rate ---
        let rates = self.device_rates();
        let sys_rate = self.snap.pw_u32("clock.rate");
        section(ui, "Frequência de amostragem", |ui| {
            ui.horizontal(|ui| {
                label_cell(ui, "GT-1000");
                let text = if self.chosen_rate > 0 {
                    format!("{:6} Hz", self.chosen_rate)
                } else {
                    "--- Hz".to_string()
                };
                ui.add_enabled_ui(rates.len() > 1, |ui| {
                    egui::ComboBox::from_id_salt("rate")
                        .selected_text(RichText::new(text).monospace())
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            for r in &rates {
                                ui.selectable_value(
                                    &mut self.chosen_rate,
                                    *r,
                                    RichText::new(format!("{r:6} Hz")).monospace(),
                                );
                            }
                        });
                });
                if rates.len() == 1 {
                    ui.label(RichText::new("(a única que o aparelho oferece)").size(11.0).color(MUTED));
                }
            });
            row(
                ui,
                "Sistema (PipeWire)",
                if sys_rate > 0 {
                    format!("{sys_rate} Hz")
                } else {
                    "desconhecida".to_string()
                },
            );
            ui.add_space(4.0);
            ui.add_enabled(
                self.chosen_rate > 0 && self.snap.pipewire_found,
                egui::Checkbox::new(
                    &mut self.match_rate,
                    "Pôr o sistema à frequência do GT-1000 (menos conversões, menos atraso)",
                ),
            );
        });

        // --- Buffer ---
        let rate = self.system_rate();
        let samples = buffer_samples(rate, self.position);
        let forced_q = self.snap.pw_u32("clock.force-quantum");
        section(ui, "Tamanho do buffer de áudio", |ui| {
            buffer_slider(ui, &mut self.position, self.snap.pipewire_found);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{samples:5} amostras ({rate:6} Hz)"))
                        .monospace()
                        .color(INK),
                );
                ui.label(
                    RichText::new(format!("≈ {:.1} ms", latency_ms(samples, rate)).replace('.', ","))
                        .color(ACCENT)
                        .strong(),
                );
            });
            ui.label(
                RichText::new(
                    "Mais pequeno = menos atraso ao tocar. Maior = som mais estável, sem estalos.",
                )
                .size(11.0)
                .color(MUTED),
            );
            row(
                ui,
                "Em uso agora",
                if forced_q > 0 {
                    format!("{forced_q} amostras (fixado)")
                } else {
                    format!(
                        "automático ({} amostras)",
                        self.snap.pipewire.get("clock.quantum").cloned().unwrap_or("—".into())
                    )
                },
            );
            if !self.snap.pipewire_found {
                ui.label(
                    RichText::new("O PipeWire não respondeu: não é possível mudar o buffer.")
                        .color(BAD),
                );
            }
        });

        // --- Audio devices ---
        let split = !self.snap.split_modules.is_empty();
        let can_split = self.snap.sink.is_some() || self.snap.source.is_some();
        section(ui, "Saídas e entradas de áudio", |ui| {
            let sink = self.snap.sink.clone();
            let mut test_pair: Option<usize> = None;
            egui::Grid::new("pairs").num_columns(4).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new("Nome").color(MUTED));
                ui.label(RichText::new("Canais USB").color(MUTED));
                ui.label(RichText::new("Aparelho próprio").color(MUTED));
                ui.label(RichText::new("Teste de som").color(MUTED));
                ui.end_row();
                for (i, name) in AUDIO_PAIRS.iter().enumerate() {
                    ui.label(RichText::new(format!("{name} (GT-1000)")).strong().color(INK));
                    ui.label(format!("{}–{}", i * 2 + 1, i * 2 + 2));
                    ui.label(if split {
                        RichText::new("criado").color(OK)
                    } else {
                        RichText::new("—").color(MUTED)
                    });
                    if ui
                        .add_enabled(sink.is_some(), egui::Button::new("Tocar"))
                        .on_hover_text("Toca um apito curto e baixo só nestes dois canais")
                        .clicked()
                    {
                        test_pair = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let (Some(i), Some(s)) = (test_pair, sink) {
                system::play_test_tone(&s, i);
                self.message = Some((
                    format!(
                        "A tocar um apito nos canais {}–{}. Por que saída do GT-1000 o ouviu?",
                        i * 2 + 1,
                        i * 2 + 2
                    ),
                    true,
                ));
            }
            ui.add_space(6.0);
            let label = if split {
                "Remover aparelhos MAIN, DRY e SUB"
            } else {
                "Criar aparelhos MAIN, DRY e SUB"
            };
            if ui.add_enabled(can_split, egui::Button::new(label)).clicked() {
                self.toggle_split();
            }
            ui.label(
                RichText::new(
                    "No Linux o GT-1000 aparece como um só aparelho de 6 canais. Este botão separa-o em três pares com os nomes do Windows.",
                )
                .size(11.0)
                .color(MUTED),
            );
        });

        // --- MIDI ---
        let midi = self.snap.midi.clone();
        section(ui, "MIDI", |ui| {
            if midi.is_empty() {
                ui.label(RichText::new("Nenhuma porta MIDI do GT-1000 encontrada.").color(MUTED));
            }
            for (i, m) in midi.iter().enumerate() {
                let role = MIDI_NAMES.get(i).copied().unwrap_or("");
                row(ui, role, format!("{}  ·  {}", m.name, m.hw));
            }
        });
    }

    fn help_view(&mut self, ui: &mut egui::Ui) {
        section(ui, "Ajuda", |ui| {
            for (q, a) in HELP {
                ui.label(RichText::new(*q).strong().color(INK));
                ui.label(RichText::new(*a).color(MUTED));
                ui.add_space(8.0);
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let screenshot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1).cloned());
    let start_tab = match args
        .iter()
        .position(|a| a == "--tab")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
    {
        Some("pipewire") => Tab::PipeWire,
        Some("ajuda") | Some("help") => Tab::Help,
        _ => Tab::Gt1000,
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GT-1000 — Definições para Linux")
        .with_inner_size([600.0, 900.0])
        .with_min_inner_size([480.0, 520.0]);
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions {
        viewport,
        run_and_return: true,
        ..Default::default()
    };
    eframe::run_native(
        "gt1000-linux-settings",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            let mut app = App::new(screenshot);
            app.tab = start_tab;
            Ok(Box::new(app))
        }),
    )
}
