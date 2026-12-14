// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use eframe::egui::{self, Button, Color32 as C, Rect, RichText as Text, StrokeKind, vec2};
use std::thread::{self, JoinHandle};

const ACCENT: C = C::from_rgb(184, 170, 255);
const INK: C = C::from_rgb(16, 18, 26);
const PANEL: C = C::from_rgb(27, 30, 41);
const MUTED: C = C::from_rgb(169, 177, 196);
const PALETTE: [Rgb; 8] = [
    [160, 32, 255],
    [255, 33, 105],
    [255, 73, 42],
    [255, 160, 20],
    [0, 255, 142],
    [0, 215, 255],
    [33, 92, 255],
    [255, 255, 255],
];
const ZONE_LABELS: [&str; 4] = ["0 · Power", "1 · Front ring", "2 · Unused", "3 · Side logo"];
fn paint([r, g, b]: Rgb) -> C {
    C::from_rgb(r, g, b)
}
fn preview_colors(scene: &Scene, rgb: Rgb) -> (Rgb, Rgb) {
    if scene.effect == Effect::Zones {
        (scene.colors[1], scene.colors[0])
    } else {
        (rgb, rgb)
    }
}

enum Reply {
    Probe(String),
    Applied { message: String, level: u8 },
}

struct Lights {
    scene: Scene,
    job: Option<JoinHandle<Result<Reply>>>,
    message: Result<String>,
}

impl Lights {
    fn send(&mut self, scene: Scene) {
        self.job = Some(thread::spawn(move || {
            scene.run().map(|message| Reply::Applied {
                message,
                level: scene.level,
            })
        }));
    }
    fn finish(&mut self, result: Result<Reply>) {
        self.message = result.map(|reply| match reply {
            Reply::Probe(message) => message,
            Reply::Applied { message, level } => {
                self.scene.level = level;
                message
            }
        });
    }
    fn preview(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(210., 320.), egui::Sense::hover());
        let p = ui.painter();
        let center = rect.center() - vec2(0., 10.);
        let shape = |w, h| Rect::from_center_size(center, vec2(w, h));
        p.rect_filled(rect, 16, PANEL);
        p.rect_filled(shape(148., 260.), 74, C::from_rgb(150, 154, 164));
        p.rect_filled(shape(143., 255.), 72, C::from_rgb(221, 222, 227));
        p.rect_filled(shape(124., 236.), 62, INK);
        p.rect_filled(shape(116., 228.), 58, C::from_rgb(7, 9, 16));
        for i in -5_i32..=5 {
            let dx = i as f32 * 8.;
            let dy = 48. + (46f32.powi(2) - dx * dx).sqrt();
            p.line_segment(
                [center + vec2(dx, -dy), center + vec2(dx, dy)],
                (3., C::from_gray(28)),
            );
        }
        let mut rgb = self.scene.colors[0];
        let mut scale = (self.scene.level as f32 / 100.).sqrt();
        if matches!(self.scene.effect, Effect::Cycle | Effect::Breathe) {
            if self.scene.level > 0
                && ui.is_rect_visible(rect)
                && ui.input(|i| i.focused && i.viewport().minimized != Some(true))
            {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(40));
            }
            let t = ui.input(|i| i.time / 2.);
            if self.scene.effect == Effect::Cycle {
                let index = t as usize % CYCLE.len();
                let a = CYCLE[index];
                let b = CYCLE[(index + 1) % CYCLE.len()];
                rgb =
                    std::array::from_fn(|i| egui::lerp(a[i] as f64..=b[i] as f64, t.fract()) as u8);
            } else {
                scale *= (0.5 + 0.5 * (t * std::f64::consts::PI).cos()) as f32;
            }
        }
        let (ring_rgb, power_rgb) = preview_colors(&self.scene, rgb);
        let ring = paint(ring_rgb).gamma_multiply(scale);
        for (width, fade) in [(16., 0.12), (9., 0.28), (3., 1.)] {
            p.rect_stroke(
                shape(48., 192.),
                24,
                (width, ring.gamma_multiply(fade)),
                StrokeKind::Middle,
            );
        }
        p.rect_filled(shape(36., 180.), 18, C::from_rgb(32, 35, 44));
        let button = center - vec2(0., 68.);
        p.circle_filled(button, 10., INK);
        let power = paint(power_rgb).gamma_multiply(scale);
        p.circle_filled(button, 7., power);
        for i in 0..4 {
            p.rect_filled(
                Rect::from_center_size(center + vec2(0., i as f32 * 20. - 23.), vec2(6., 13.)),
                2,
                C::from_gray(9),
            );
        }
        for dy in [55., 68.] {
            p.circle_filled(center + vec2(0., dy), 4., INK);
        }
        p.text(
            rect.center_bottom() - vec2(0., 18.),
            egui::Align2::CENTER_CENTER,
            "COLOUR PREVIEW",
            egui::FontId::monospace(11.),
            MUTED,
        );
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(416.);
        ui.spacing_mut().item_spacing = vec2(8., 10.);
        ui.label(Text::new("Effect").size(16.).strong());
        ui.horizontal(|ui| {
            for (effect, name) in [
                (Effect::Solid, "Solid"),
                (Effect::Breathe, "Breathe"),
                (Effect::Cycle, "Cycle"),
                (Effect::Zones, "Zones"),
            ] {
                let active = self.scene.effect == effect;
                if ui
                    .add_sized(
                        [98., 34.],
                        Button::new(Text::new(name).color(if active { INK } else { C::WHITE }))
                            .fill(if active { ACCENT } else { PANEL })
                            .corner_radius(8),
                    )
                    .clicked()
                {
                    self.scene.effect = effect;
                }
            }
        });
        ui.allocate_ui(vec2(416., 96.), |ui| {
            ui.spacing_mut().interact_size = vec2(40., 30.);
            match self.scene.effect {
                Effect::Zones => {
                    ui.label("Mapped on R10 fw 1.1.6; run zone-walk to verify yours.");
                    ui.horizontal(|ui| {
                        for (i, color) in self.scene.colors.iter_mut().enumerate() {
                            ui.vertical(|ui| {
                                ui.set_width(95.);
                                ui.label(ZONE_LABELS[i]);
                                ui.color_edit_button_srgb(color);
                            });
                        }
                    });
                }
                Effect::Cycle => {
                    ui.label("Smooth colour cycle");
                    ui.horizontal(|ui| {
                        for rgb in crate::CYCLE {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(132., 30.), egui::Sense::hover());
                            ui.painter().rect_filled(r, 7, paint(rgb));
                        }
                    });
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgb(&mut self.scene.colors[0]);
                        ui.monospace(format!("#{}", hex(self.scene.colors[0])));
                        ui.label(Text::new("Click the colour to customise").color(MUTED));
                    });
                    ui.horizontal(|ui| {
                        for rgb in PALETTE {
                            if ui
                                .add_sized(
                                    [45., 30.],
                                    Button::new("").fill(paint(rgb)).corner_radius(8),
                                )
                                .on_hover_text(hex(rgb))
                                .clicked()
                            {
                                self.scene.colors[0] = rgb;
                            }
                        }
                    });
                }
            }
        });
        ui.label(Text::new("Brightness").size(16.).strong());
        ui.spacing_mut().slider_width = 345.;
        ui.add(egui::Slider::new(&mut self.scene.level, 0..=100).suffix("%"));
        ui.add_space(16.);
        ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [270., 44.],
                    Button::new(Text::new("Apply lighting").color(INK).strong().size(16.))
                        .fill(ACCENT)
                        .corner_radius(10),
                )
                .clicked()
            {
                self.send(self.scene);
            }
            if ui
                .add_sized(
                    [138., 44.],
                    Button::new("Lights off").fill(PANEL).corner_radius(10),
                )
                .clicked()
            {
                self.send(Scene {
                    effect: Effect::Dim,
                    level: 0,
                    ..self.scene
                });
            }
        });
    }
}
impl eframe::App for Lights {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Controller task stopped".into()));
            self.finish(result);
        }
        let busy = self.job.is_some();
        if busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(70));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(INK).inner_margin(26))
            .show(ctx, |ui| {
                ui.label(
                    Text::new("ALIENWARE   /   AURORA R10")
                        .monospace()
                        .size(13.)
                        .color(ACCENT),
                );
                ui.label(
                    Text::new("Case lighting")
                        .strong()
                        .size(30.)
                        .color(C::WHITE),
                );
                ui.add_space(18.);
                ui.horizontal_top(|ui| {
                    self.preview(ui);
                    ui.add_space(14.);
                    ui.add_enabled_ui(!busy, |ui| ui.vertical(|ui| self.controls(ui)));
                });
                ui.add_space(15.);
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Contacting the lighting controller…");
                    });
                } else {
                    match &self.message {
                        Ok(m) => ui.label(Text::new(m).color(MUTED)),
                        Err(m) => ui.label(Text::new(m).color(C::LIGHT_RED)),
                    };
                }
            });
    }
}
pub fn run() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720., 490.])
            .with_min_inner_size([720., 490.])
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "R10 Lights",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Lights {
                scene: Scene::load().unwrap_or_default(),
                job: Some(thread::spawn(|| {
                    Controller::open().map(|d| Reply::Probe(d.description))
                })),
                message: Ok(String::new()),
            }))
        }),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_updates_level_only_after_success_and_keeps_the_selected_effect() {
        let mut lights = Lights {
            scene: Scene {
                effect: Effect::Breathe,
                ..Scene::default()
            },
            job: None,
            message: Ok(String::new()),
        };
        lights.finish(Ok(Reply::Probe("Ready".into())));
        assert_eq!(lights.scene.level, 40);
        lights.finish(Err("Busy".into()));
        assert_eq!(lights.scene.level, 40);
        lights.finish(Ok(Reply::Applied {
            message: "Off".into(),
            level: 0,
        }));
        assert_eq!(lights.scene.level, 0);
        assert_eq!(lights.scene.effect, Effect::Breathe);
    }

    #[test]
    fn preview_maps_zone_0_to_power_and_zone_1_to_front_ring() {
        let zones = Scene {
            effect: Effect::Zones,
            colors: [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]],
            level: 80,
        };
        assert_eq!(preview_colors(&zones, [99, 99, 99]), ([4, 5, 6], [1, 2, 3]));
        let solid = Scene::default();
        assert_eq!(
            preview_colors(&solid, [10, 20, 30]),
            ([10, 20, 30], [10, 20, 30])
        );
    }
}
