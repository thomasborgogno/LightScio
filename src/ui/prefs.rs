//! Look and behaviour preferences (kept across projects), the dark theme and the fonts.

use crate::app::*;
use crate::i18n::ts;
use egui::{Color32, RichText};
use std::sync::Arc;

/// The built-in font lacks many symbols (↶ ⧉ ● ▼ …): add the system symbol
/// fonts as fallbacks so every icon is drawn instead of an empty square.
fn setup_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\seguisym.ttf",
        r"C:\Windows\Fonts\seguiemj.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/Library/Fonts/Arial Unicode.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    let mut added = 0;
    for (i, p) in candidates.iter().enumerate() {
        if let Ok(bytes) = std::fs::read(p) {
            let name = format!("sys_symbols_{i}");
            fonts
                .font_data
                .insert(name.clone(), Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(name.clone());
            }
            added += 1;
        }
    }
    if added > 0 {
        ctx.set_fonts(fonts);
    }
}

pub fn setup_style(ctx: &egui::Context) {
    setup_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(20, 21, 27);
    v.window_fill = Color32::from_rgb(24, 25, 32);
    v.extreme_bg_color = Color32::from_rgb(12, 12, 16);
    v.faint_bg_color = Color32::from_rgb(28, 29, 37);
    v.selection.bg_fill = Color32::from_rgb(170, 110, 20);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(255, 210, 120));
    v.widgets.hovered.bg_fill = Color32::from_rgb(55, 57, 70);
    v.widgets.inactive.bg_fill = Color32::from_rgb(40, 42, 52);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 42, 52);
    ctx.set_visuals(v);
    apply_prefs(ctx, &Prefs::default());
}

/// Look preferences, kept across projects.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Text size multiplier.
    pub text_scale: f32,
    /// Button / control size multiplier.
    pub button_scale: f32,
    pub check_updates: bool,
    pub update_repo: String,
    pub skip_version: String,
    pub last_update_check: u64,
    /// "auto" (system), "it" or "en".
    pub language: String,
    /// Check the fixture library for updates (once a day) and install them.
    pub ofl_auto: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            text_scale: 1.0,
            button_scale: 1.0,
            check_updates: true,
            update_repo: crate::update::DEFAULT_REPO.to_string(),
            skip_version: String::new(),
            last_update_check: 0,
            language: "auto".to_string(),
            ofl_auto: true,
        }
    }
}

pub fn apply_prefs(ctx: &egui::Context, p: &Prefs) {
    let base = egui::Style::default();
    let t = p.text_scale.clamp(0.6, 2.5);
    let b = p.button_scale.clamp(0.6, 3.0);
    ctx.style_mut(|s| {
        for (style, font) in s.text_styles.iter_mut() {
            if let Some(def) = base.text_styles.get(style) {
                font.size = def.size * t;
            }
        }
        s.spacing.item_spacing = egui::vec2(7.0, 5.0) * b.sqrt();
        s.spacing.button_padding = egui::vec2(8.0, 3.0) * b;
        s.spacing.interact_size = egui::vec2(40.0 * b, 18.0 * b.max(t * 0.9));
        s.spacing.icon_width = 14.0 * b;
        s.spacing.icon_width_inner = 8.0 * b;
        s.spacing.slider_width = 100.0 * b;
        s.spacing.combo_height = 200.0 * b.max(1.0);
    });
}

impl App {
    pub fn ui_prefs(&mut self, ctx: &egui::Context) {
        if !self.show_prefs {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let mut lang_changed = false;
        egui::Window::new(ts("⚙ Preferenze"))
            .open(&mut open)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                egui::Grid::new("prefs")
                    .num_columns(2)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(ts("Dimensione testi"));
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.prefs.text_scale, 0.7..=2.0)
                                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                            )
                            .changed();
                        ui.end_row();
                        ui.label(ts("Dimensione pulsanti"));
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.prefs.button_scale, 0.7..=2.5)
                                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                            )
                            .changed();
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    ui.label(ts("Lingua"));
                    let cur = self.prefs.language.clone();
                    let name = |c: &str| match c {
                        "it" => "Italiano",
                        "en" => "English",
                        _ => ts("Automatica (sistema)"),
                    };
                    egui::ComboBox::from_id_salt("lang")
                        .selected_text(name(&cur))
                        .show_ui(ui, |ui| {
                            for c in ["auto", "it", "en"] {
                                if ui.selectable_label(cur == c, name(c)).clicked() && cur != c {
                                    self.prefs.language = c.to_string();
                                    lang_changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    if ui.button(ts("Ripristina")).clicked() {
                        self.prefs.text_scale = 1.0;
                        self.prefs.button_scale = 1.0;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(ts("Le preferenze valgono per tutti i progetti."))
                            .size(11.0)
                            .color(Color32::GRAY),
                    );
                });
                self.ui_update_prefs(ui);
            });
        if changed {
            apply_prefs(ctx, &self.prefs);
        }
        if lang_changed {
            crate::i18n::set_english(crate::i18n::resolve(&self.prefs.language));
            // generic fixture names follow the language
            self.catalog = crate::catalog::builtin();
        }
        if !open {
            self.show_prefs = false;
        }
    }

}
