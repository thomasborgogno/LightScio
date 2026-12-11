//! Editor of the standard scenes of the control web app (fast and slow): one scene each,
//! for any song, lit over the show when it goes wrong. No timeline: only the looks of the
//! groups, as in the scene inspector of the Show tab.

use crate::app::*;
use crate::autoshow;
use crate::i18n::ts;
use crate::live::Standard;
use crate::ui::inspector::{groups_ui, quick_edits_ui};
use egui::{Color32, RichText};

impl App {
    /// The window of the editor, when `standard_edit` says which scene (true: the fast one).
    pub fn ui_standard(&mut self, ctx: &egui::Context) {
        let Some(fast) = self.standard_edit else { return };
        let kind = if fast { Standard::Fast } else { Standard::Slow };
        let rows = self.look_rows();
        let slots = self.project.look_slots();
        let edited = if fast { &self.project.settings.standard_fast } else { &self.project.settings.standard_slow };
        let custom = edited.is_some();
        let mut cue = edited.clone().unwrap_or_else(|| autoshow::standard_cue(&self.project, &self.catalog, fast, 0));
        cue.fix(slots);
        let before = cue.clone();
        let lit = crate::live::lock(&self.shared).standard == Some(kind);
        let mut open = true;
        let (mut regen, mut reset, mut switch, mut try_it) = (false, false, None, None);
        egui::Window::new(ts("Scene standard"))
            .open(&mut open)
            .default_width(430.0)
            .default_height(620.0)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(ts("Le scene che la web app accende al posto dello show quando qualcosa va storto (ad es. un brano che finisce diversamente dal previsto). Valgono per tutti i brani e restano accese finché non le spegni o non parte il brano successivo."))
                        .size(11.0)
                        .color(Color32::GRAY),
                );
                ui.horizontal(|ui| {
                    for (f, label) in [(true, ts("⚡ Veloce")), (false, ts("🌙 Lenta"))] {
                        if ui.add(egui::Button::selectable(fast == f, RichText::new(label).size(15.0))).clicked() && fast != f {
                            switch = Some(f);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if custom {
                        ui.label(RichText::new(ts("Personalizzata")).color(Color32::from_rgb(255, 190, 70)));
                        if ui.button(ts("⟲ Torna all'automatica")).on_hover_text(ts("Dimentica le modifiche: la scena torna quella fatta dalle regole per i fari del progetto")).clicked() {
                            reset = true;
                        }
                    } else {
                        ui.label(RichText::new(ts("Automatica: fatta dalle regole dello show automatico per i fari del progetto. Modificala qui sotto per personalizzarla.")).color(Color32::GRAY));
                    }
                });
                if ui
                    .add(egui::Button::selectable(lit, ts("👁 Accendi per provare")))
                    .on_hover_text(ts("Accende questa scena sopra lo show (anche sull'uscita DMX), come il pulsante della web app"))
                    .clicked()
                {
                    try_it = Some(!lit);
                }
                ui.label(RichText::new(ts("Effetti e movimenti vanno a 120 BPM (1 battito = mezzo secondo).")).size(11.0).color(Color32::GRAY));
                ui.separator();
                quick_edits_ui(ui, &mut cue, &rows, Some(&mut regen));
                ui.separator();
                groups_ui(ui, &mut cue, &rows, self.show_all_groups, if fast { u64::MAX } else { u64::MAX - 1 });
                ui.checkbox(&mut self.show_all_groups, ts("Mostra anche i gruppi senza fari"));
            });
        if regen {
            let salt = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1).max(1);
            cue.looks = autoshow::standard_cue(&self.project, &self.catalog, fast, salt).looks;
        }
        let slot = if fast { &mut self.project.settings.standard_fast } else { &mut self.project.settings.standard_slow };
        if reset {
            *slot = None;
        } else if cue != before {
            *slot = Some(cue);
        }
        let mut s = crate::live::lock(&self.shared);
        if let Some(on) = try_it {
            s.set_standard(on.then_some(kind));
            self.standard_trying = on;
        }
        // the scene tried follows the editor; closing the editor switches it off
        if let Some(f) = switch {
            self.standard_edit = Some(f);
            if self.standard_trying && lit {
                s.set_standard(Some(if f { Standard::Fast } else { Standard::Slow }));
            }
        }
        if !open {
            self.standard_edit = None;
            if self.standard_trying && s.standard.is_some() {
                s.set_standard(None);
            }
            self.standard_trying = false;
        }
    }
}
