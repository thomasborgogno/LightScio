//! The bar on top (File menu, tabs, MIDI / DMX status) and the status line at the bottom.

use crate::app::*;
use crate::i18n::{t, ts};
use egui::{Color32, RichText};

impl App {
    pub fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(ts("◉ LightSciò")).strong().size(17.0).color(Color32::from_rgb(255, 196, 60)));
                ui.separator();
                ui.menu_button(ts("File"), |ui| {
                    if ui.button(ts("Nuovo progetto")).clicked() {
                        self.request_action(FileAction::New);
                        ui.close();
                    }
                    if ui.button(ts("Apri…")).clicked() {
                        self.request_action(FileAction::Open);
                        ui.close();
                    }
                    if ui.button(ts("Salva")).clicked() {
                        self.save(false);
                        ui.close();
                    }
                    if ui.button(ts("Salva con nome…")).clicked() {
                        self.save(true);
                        ui.close();
                    }
                    if ui
                        .button(ts("Ricollega tracce…"))
                        .on_hover_text(ts("Indica la nuova cartella degli MP3 dopo aver spostato il progetto su un altro computer"))
                        .clicked()
                    {
                        self.relink_dialog();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(ts("Esporta traccia MIDI del brano…")).clicked() {
                        self.export_midi(false);
                        ui.close();
                    }
                    if ui.button(ts("Esporta MIDI di tutti i brani…")).clicked() {
                        self.export_midi(true);
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(ts("Adatta show esistente…"))
                        .on_hover_text(ts("Importa brani e show da un altro progetto adattandoli ai fari di questo"))
                        .clicked()
                    {
                        self.open_adapt();
                        ui.close();
                    }
                    if ui.button(ts("Esporta setup luci…")).on_hover_text(ts("Salva palco e fari in un file, per riusarli in altri progetti")).clicked() {
                        self.export_rig();
                        ui.close();
                    }
                    if ui
                        .button(ts("Importa setup luci…"))
                        .on_hover_text(ts("Carica palco e fari da un file di setup o da un altro show"))
                        .clicked()
                    {
                        self.pick_rig_import();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(ts("⚙ Preferenze…")).clicked() {
                        self.show_prefs = true;
                        ui.close();
                    }
                    if ui.button(ts("⬆ Controlla aggiornamenti…")).clicked() {
                        self.show_prefs = true;
                        self.update.dismissed = false;
                        self.start_update_check(true);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(ts("Carica il progetto demo")).clicked() {
                        self.request_action(FileAction::Demo);
                        ui.close();
                    }
                });
                ui.separator();
                for (t, label) in [
                    (Tab::Rig, ts("🔦 Fari e palco")),
                    (Tab::Songs, ts("🎵 Brani e analisi")),
                    (Tab::Show, ts("💡 Show")),
                    (Tab::Live, ts("🔴 Live")),
                ] {
                    let sel = self.tab == t;
                    let txt = RichText::new(label).size(14.0);
                    if ui.add(egui::Button::selectable(sel, txt)).clicked() {
                        self.tab = t;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚙").on_hover_text(ts("Preferenze: dimensione di testi e pulsanti")).clicked() {
                        self.show_prefs = !self.show_prefs;
                    }
                    ui.label(RichText::new(&self.project.name).color(Color32::GRAY));
                    if !self.manual.values.is_empty() {
                        let n = self.manual.count();
                        let b = egui::Button::new(RichText::new(t(&format!("🎚 {n} canali manuali ✕"))).color(Color32::BLACK)).fill(Color32::from_rgb(255, 170, 40));
                        if ui.add(b).on_hover_text(ts("Questi canali sono impostati a mano e sovrascrivono lo show. Clic: tornano tutti allo show.")).clicked() {
                            self.manual = Default::default();
                        }
                    }
                    let (live, ok) = {
                        let s = self.shared.lock();
                        match s {
                            Ok(s) => (s.dmx.port.is_some(), s.dmx_status.starts_with("Collegato")),
                            Err(_) => (false, false),
                        }
                    };
                    let (c, t) = if live && ok {
                        (Color32::from_rgb(80, 220, 120), ts("DMX attivo"))
                    } else if live {
                        (Color32::from_rgb(240, 160, 60), ts("DMX in attesa"))
                    } else {
                        (Color32::GRAY, ts("DMX spento"))
                    };
                    ui.label(RichText::new(format!("● {t}")).color(c));
                    let m = if self.midi.conn.is_some() { (ts("● MIDI in ascolto"), Color32::from_rgb(80, 220, 120)) } else { (ts("● MIDI spento"), Color32::GRAY) };
                    ui.label(RichText::new(m.0).color(m.1));
                });
            });
            ui.add_space(2.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                for j in &self.jobs {
                    let p = j.progress.lock().map(|p| p.clone()).unwrap_or_default();
                    ui.spinner();
                    ui.label(crate::i18n::t(&format!(
                        "{} — {} ({:.0}s)",
                        j.label,
                        p.msg,
                        j.started.elapsed().as_secs_f32()
                    )));
                    if p.frac > 0.0 {
                        ui.add(egui::ProgressBar::new(p.frac).desired_width(120.0));
                    }
                    ui.separator();
                }
                ui.label(RichText::new(t(&self.status)).color(Color32::from_rgb(190, 190, 205)));
                if self.tab == Tab::Show {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.zoom_controls(ui));
                }
            });
        });
    }

}
