//! "Adatta show esistente": import the songs and the show of another project
//! into this one (which has a different lighting rig), mapping the effects of
//! the old fixture groups onto the groups of this rig. The other file is
//! never modified.

use crate::app::*;
use crate::files::load_project;
use crate::i18n::{t, ts};
use crate::model::*;
use egui::{Color32, RichText};

pub struct AdaptState {
    pub source: Option<Project>,
    pub source_name: String,
    /// Which songs of the source to import.
    pub songs: Vec<bool>,
    /// For each group id of THIS rig: the source group id it takes the effects from.
    pub map: Vec<Option<u32>>,
    pub replace_same_name: bool,
    pub error: String,
}

fn fallback(g: GroupKind) -> &'static [GroupKind] {
    match g {
        GroupKind::FrontWash => &[GroupKind::FrontWash, GroupKind::BackWash, GroupKind::Bars, GroupKind::Extra],
        GroupKind::BackWash => &[GroupKind::BackWash, GroupKind::FrontWash, GroupKind::Bars, GroupKind::Extra],
        GroupKind::Blinders => &[GroupKind::Blinders],
        GroupKind::HeadsFront => &[GroupKind::HeadsFront, GroupKind::HeadsBack],
        GroupKind::HeadsBack => &[GroupKind::HeadsBack, GroupKind::HeadsFront],
        GroupKind::Strobes => &[GroupKind::Strobes],
        GroupKind::Bars => &[GroupKind::Bars, GroupKind::BackWash, GroupKind::FrontWash],
        GroupKind::Extra => &[GroupKind::Extra, GroupKind::BackWash, GroupKind::FrontWash],
    }
}

impl App {
    pub fn open_adapt(&mut self) {
        self.adapt = Some(AdaptState {
            source: None,
            source_name: String::new(),
            songs: vec![],
            map: vec![None; self.project.look_slots()],
            replace_same_name: true,
            error: String::new(),
        });
    }

    fn group_summary(&self, p: &Project, g: u32) -> (usize, String) {
        let m: Vec<&FixtureInstance> = p.fixtures.iter().filter(|f| f.group == g).collect();
        let types: std::collections::BTreeSet<String> =
            m.iter().filter_map(|f| p.def(&self.catalog, &f.def_id)).map(|d| d.kind.label().to_string()).collect();
        (m.len(), types.into_iter().collect::<Vec<_>>().join(", "))
    }

    pub fn ui_adapt(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.adapt.take() else { return };
        let mut open = true;
        let mut import = false;
        egui::Window::new(ts("Adatta show esistente")).open(&mut open).default_width(660.0).resizable(true).show(ctx, |ui| {
            ui.label(ts("Importa i brani e lo show di un altro progetto adattandoli ai fari di questo progetto: brani, parti, scene e colpi restano uguali, gli effetti di ogni gruppo di fari vengono trasferiti ai gruppi di questo setup."));
            ui.label(RichText::new(ts("Il file da cui importi non viene modificato.")).strong());
            if self.project.fixtures.is_empty() {
                ui.label(RichText::new(ts("Questo progetto non ha ancora fari: aggiungili prima in «Fari e palco».")).color(Color32::from_rgb(255, 150, 80)));
                return;
            }
            ui.separator();
            ui.label(RichText::new(ts("1. Scegli lo show da adattare")).heading());
            ui.horizontal(|ui| {
                if ui.button(ts("📂 Apri show…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter(ts("Show luci"), &["luci", "json"]).pick_file() {
                        match load_project(&p) {
                            Ok(src) => {
                                let used = |p: &Project, id: u32| p.fixtures.iter().any(|f| f.group == id);
                                st.map = vec![None; self.project.look_slots()];
                                for g in self.project.groups.iter().filter(|g| used(&self.project, g.id)) {
                                    // a group with the same name and kind, else the kind that fits best
                                    let pick = src
                                        .groups
                                        .iter()
                                        .find(|s| used(&src, s.id) && s.kind == g.kind && s.label() == g.label())
                                        .or_else(|| fallback(g.kind).iter().find_map(|k| src.groups.iter().find(|s| used(&src, s.id) && s.kind == *k)))
                                        .map(|s| s.id);
                                    if let Some(slot) = st.map.get_mut(g.id as usize) {
                                        *slot = pick;
                                    }
                                }
                                st.songs = vec![true; src.songs.len()];
                                st.source_name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                st.source = Some(src);
                                st.error.clear();
                            }
                            Err(e) => st.error = e,
                        }
                    }
                }
                if let Some(src) = &st.source {
                    ui.label(RichText::new(t(&format!("«{}»: {} brani, {} fari", st.source_name, src.songs.len(), src.fixtures.len()))).color(Color32::from_rgb(120, 220, 140)));
                }
            });
            if !st.error.is_empty() {
                ui.label(RichText::new(t(&st.error)).color(Color32::from_rgb(255, 140, 80)));
            }
            let Some(src) = st.source.clone() else { return };
            ui.separator();
            ui.label(RichText::new(ts("2. Brani da importare")).heading());
            egui::ScrollArea::vertical().id_salt("adapt_songs").max_height(150.0).show(ui, |ui| {
                for (i, s) in src.songs.iter().enumerate() {
                    let exists = self.project.songs.iter().any(|x| x.name == s.name);
                    let mut label = format!("{:>3}  {}  ({} {})", s.program, s.name, s.cues.len(), ts("scene"));
                    if exists {
                        label.push_str(&format!("  — {}", ts("già presente")));
                    }
                    ui.checkbox(&mut st.songs[i], label);
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button(ts("Tutti")).clicked() {
                    st.songs.iter_mut().for_each(|x| *x = true);
                }
                if ui.small_button(ts("Nessuno")).clicked() {
                    st.songs.iter_mut().for_each(|x| *x = false);
                }
                ui.checkbox(&mut st.replace_same_name, ts("Sostituisci i brani con lo stesso nome"));
            });
            ui.separator();
            ui.label(RichText::new(ts("3. Da quale gruppo dello show prende gli effetti ogni gruppo di questo progetto")).heading());
            let src_groups: Vec<(u32, String, usize, String)> = src
                .groups
                .iter()
                .map(|g| {
                    let (n, t) = self.group_summary(&src, g.id);
                    (g.id, g.label(), n, t)
                })
                .filter(|x| x.2 > 0)
                .collect();
            let src_name = |id: u32| src_groups.iter().find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_else(|| "?".into());
            if st.map.len() < self.project.look_slots() {
                st.map.resize(self.project.look_slots(), None);
            }
            egui::Grid::new("adapt_map").num_columns(3).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new(ts("Gruppo di questo progetto")).strong());
                ui.label(RichText::new(ts("Fari")).strong());
                ui.label(RichText::new(ts("Prende colori, intensità, effetti e movimenti da")).strong());
                ui.end_row();
                for g in &self.project.groups {
                    let (n, types) = self.group_summary(&self.project, g.id);
                    if n == 0 {
                        continue;
                    }
                    ui.label(g.label());
                    ui.label(format!("{n} · {types}"));
                    let cur = &mut st.map[g.id as usize];
                    let txt = match cur {
                        Some(s) => src_name(*s),
                        None => ts("— spento —").to_string(),
                    };
                    egui::ComboBox::from_id_salt(("adapt", g.id)).width(280.0).selected_text(txt).show_ui(ui, |ui| {
                        for (og, oname, on, ot) in &src_groups {
                            ui.selectable_value(cur, Some(*og), format!("{oname}  ({on} · {ot})"));
                        }
                        ui.selectable_value(cur, None, ts("— spento —"));
                    });
                    ui.end_row();
                }
            });
            ui.label(
                RichText::new(ts("I colpi (accecatori, strobo, flash, blackout) restano uguali e usano i gruppi Accecatori/Strobo di questo progetto (o i PAR se mancano)."))
                    .size(11.0)
                    .color(Color32::GRAY),
            );
            ui.separator();
            let n = st.songs.iter().filter(|x| **x).count();
            if ui.add_enabled(n > 0, egui::Button::new(RichText::new(t(&format!("Importa {} brani nel progetto", n))).strong())).clicked() {
                import = true;
            }
        });
        if import {
            if let Some(src) = st.source.clone() {
                let mut added = 0;
                for (i, s) in src.songs.iter().enumerate() {
                    if !st.songs.get(i).copied().unwrap_or(false) {
                        continue;
                    }
                    let mut song = s.clone();
                    let slots = self.project.look_slots();
                    for c in &mut song.cues {
                        let old = std::mem::take(&mut c.looks);
                        c.looks = vec![GroupLook::default(); slots];
                        for g in &self.project.groups {
                            if let Some(Some(srcg)) = st.map.get(g.id as usize) {
                                if let Some(l) = old.get(*srcg as usize) {
                                    // positions and hand-set channels belong to the other rig
                                    c.looks[g.id as usize] = GroupLook { position: None, ..l.clone() };
                                }
                            }
                        }
                        c.channels.clear();
                        c.fix(slots);
                    }
                    if let Some(j) = self.project.songs.iter().position(|x| x.name == song.name).filter(|_| st.replace_same_name) {
                        song.program = self.project.songs[j].program;
                        self.project.songs[j] = song;
                    } else {
                        if self.project.songs.iter().any(|x| x.program == song.program) {
                            song.program = (0..128u8).find(|p| !self.project.songs.iter().any(|x| x.program == *p)).unwrap_or(song.program);
                        }
                        self.project.songs.push(song);
                    }
                    added += 1;
                }
                self.project.fix();
                self.audio_for = None;
                self.auto_audio_tried = None;
                self.waves.clear();
                self.undo.clear();
                self.sel = Sel::None;
                self.push_project();
                self.status = t(&format!("Importati {} brani adattati a questo setup luci. Ricordati di salvare il progetto.", added));
                return;
            }
        }
        if open {
            self.adapt = Some(st);
        }
    }
}
