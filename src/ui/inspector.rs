//! The inspector of the Show tab (right panel): the selected part, hit or scene
//! with the look of every group of lights.

use crate::app::*;
use crate::autoshow;
use crate::i18n::{t, ts};
use crate::model::*;
use crate::ui::c32;
use egui::{vec2, Color32, RichText, Sense};

const RATES: [(f32, &str); 7] = [
    (0.25, "1/4 di battito"),
    (0.5, "1/2 battito"),
    (1.0, "1 battito"),
    (2.0, "2 battiti"),
    (4.0, "1 battuta"),
    (8.0, "2 battute"),
    (16.0, "4 battute"),
];
const MOVE_RATES: [(f32, &str); 6] =
    [(1.0, "1 battito"), (2.0, "2 battiti"), (4.0, "1 battuta"), (8.0, "2 battute"), (16.0, "4 battute"), (32.0, "8 battute")];
const SWATCHES: [[u8; 3]; 12] = [
    [255, 0, 0],
    [255, 90, 0],
    [255, 180, 0],
    [255, 255, 255],
    [255, 214, 170],
    [0, 255, 60],
    [0, 255, 200],
    [0, 160, 255],
    [0, 40, 255],
    [120, 0, 255],
    [220, 0, 255],
    [255, 0, 120],
];

/// A group as the scene inspector shows it.
struct GroupRow {
    id: u32,
    name: String,
    /// Lights in the group.
    count: usize,
    moving: bool,
    /// Saved positions that cover some of its heads: (id, name).
    positions: Vec<(u32, String)>,
    /// Gobo choices of the first of its moving heads that has a gobo wheel (see `gobo_choices`).
    gobos: Vec<String>,
    /// Colours of the wheel of its spots (when their colour comes from a wheel): the only ones they can show.
    wheel: Vec<[u8; 3]>,
    /// Some of its lights have a prism (and it can turn).
    prism: (bool, bool),
    /// Range of the scene's tilt as the editor shows it (0 = level towards the audience,
    /// 90 = vertical): from the lowest its heads reach towards the audience to backwards.
    tilt_range: (f32, f32),
    /// Automatic groups take their look from the others (`crate::follow`): not edited here.
    scenes: SceneMode,
}

/// Lowest and highest tilt of the scene editor (0 = level towards the audience, 90 = vertical,
/// more = backwards) the moving heads among `defs` can reach: the widest of them.
fn tilt_range(defs: &[&FixtureDef]) -> (f32, f32) {
    let half = defs.iter().filter(|d| d.kind.is_moving()).map(|d| d.tilt_range * 0.5).fold(None, |m: Option<f32>, h| Some(m.map_or(h, |m| m.max(h)))).unwrap_or(135.0);
    ((90.0 - half).clamp(-90.0, 0.0), (90.0 + half).clamp(90.0, 140.0))
}

fn rate_combo(ui: &mut egui::Ui, id: impl std::hash::Hash, v: &mut f32, opts: &[(f32, &'static str)]) {
    let cur = opts.iter().min_by(|a, b| (a.0 - *v).abs().total_cmp(&(b.0 - *v).abs())).map(|x| x.1).unwrap_or("");
    egui::ComboBox::from_id_salt(id).selected_text(ts(cur)).width(110.0).show_ui(ui, |ui| {
        for (r, l) in opts {
            ui.selectable_value(v, *r, ts(l));
        }
    });
}

impl App {
    pub fn inspector(&mut self, ui: &mut egui::Ui) {
        match self.sel {
            Sel::Cue(i) => self.inspect_cue(ui, i),
            Sel::Section(i) => self.inspect_section(ui, i),
            Sel::Hit(i) => self.inspect_hit(ui, i),
            Sel::None => {
                ui.heading(ts("Come si usa"));
                ui.label(ts("• La riga «Parti» mostra strofe, ritornelli, stacchi… riconosciuti dall'analisi. Clicca una parte per modificarla, trascina il bordo per spostarla."));
                ui.label(ts("• Ogni «Scena» definisce colori, intensità, effetti e movimenti di ogni gruppo di fari fino alla scena successiva. Ogni scena diventa una nota MIDI."));
                ui.label(ts("• I «Colpi» sono accenti sopra la scena: accecatori, strobo, flash, blackout negli stacchi."));
                ui.label(ts("• Premi ▶ per l'anteprima con l'audio delle tracce."));
                ui.separator();
                if let Some(s) = self.cur_song() {
                    if let Some(a) = &s.analysis {
                        ui.label(RichText::new(&s.name).strong());
                        ui.label(crate::i18n::t(&format!("{:.1} BPM · {}/4 · {}", a.bpm, a.beats_per_bar, a.character)));
                        ui.label(crate::i18n::t(&format!("{} parti, {} scene, {} colpi", s.sections.len(), s.cues.len(), s.hits.len())));
                    }
                }
            }
        }
    }

    fn inspect_section(&mut self, ui: &mut egui::Ui, i: usize) {
        let ana = self.cur_song().and_then(|s| s.analysis.clone()).unwrap_or_default();
        let mut regen = false;
        let mut jump = None;
        let mut edit: Option<Section> = None;
        {
            let Some(s) = self.cur_song_mut() else { return };
            let Some(sec) = s.sections.get_mut(i) else { return };
            let before = sec.clone();
            ui.heading(ts("Parte del brano"));
            ui.horizontal(|ui| {
                ui.label(ts("Nome"));
                ui.text_edit_singleline(&mut sec.label);
            });
            ui.horizontal(|ui| {
                ui.label(ts("Tipo"));
                egui::ComboBox::from_id_salt("sec_kind").selected_text(sec.kind.label()).show_ui(ui, |ui| {
                    for k in SectionKind::ALL {
                        ui.selectable_value(&mut sec.kind, k, k.label());
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(ts("Intensità"));
                ui.add(egui::Slider::new(&mut sec.intensity, 0.0..=1.0).show_value(false));
                ui.label(intensity_label(sec.intensity));
            });
            if ana.free_time {
                ui.label(crate::i18n::t(&format!("Da {} a {}", fmt_time(sec.start), fmt_time(sec.end))));
            } else {
                ui.label(crate::i18n::t(&format!(
                    "Da {} (battuta {}) a {} — {:.0} battute",
                    fmt_time(sec.start),
                    ana.bar_beat(sec.start),
                    fmt_time(sec.end),
                    ((sec.end - sec.start) / ana.bar_len().max(0.1)).round()
                )));
            }
            ui.add_space(6.0);
            if ui.button(ts("▶ Ascolta da qui")).clicked() {
                jump = Some(sec.start);
            }
            if ui.button(ts("✨ Rigenera le luci di questa parte")).on_hover_text(ts("Ricrea scene e colpi di questa parte secondo tipo e intensità")).clicked() {
                regen = true;
            }
            if *sec != before {
                edit = Some(before);
            }
        }
        self.edit_undo(edit.is_some(), |s| {
            if let (Some(b), Some(sec)) = (edit.clone(), s.sections.get_mut(i)) {
                *sec = b;
            }
        });
        // a new kind: the default names follow it (after the undo snapshot above)
        if let Some(b) = &edit {
            if let Some(s) = self.cur_song_mut() {
                relabel_sections(&mut s.sections, i, b.kind);
            }
        }
        if let Some(t) = jump {
            self.seek(t);
            self.play();
        }
        if regen {
            self.push_undo();
            let layout = autoshow::Layout::of(&self.project, &self.catalog);
            if let Some(s) = self.cur_song_mut() {
                let (a, b) = (s.sections[i].start, s.sections[i].end);
                let (cues, hits) = autoshow::generate(s, &layout);
                s.cues.retain(|c| c.time < a - 1e-6 || c.time >= b - 1e-6);
                // the links of the new scenes must not meet those already in the song
                let base = s.new_link();
                s.cues.extend(cues.into_iter().filter(|c| c.time >= a - 1e-6 && c.time < b - 1e-6).map(|mut c| {
                    c.link = c.link.map(|l| l + base);
                    c
                }));
                s.tidy_links();
                s.hits.retain(|h| h.time < a - 1e-6 || h.time >= b - 1e-6);
                s.hits.extend(hits.into_iter().filter(|h| h.time >= a - 1e-6 && h.time < b - 1e-6));
                s.sort();
            }
            self.status = ts("Luci della parte rigenerate").into();
        }
    }

    fn inspect_hit(&mut self, ui: &mut egui::Ui, i: usize) {
        let mut delete = false;
        let mut edit: Option<(Hit, bool)> = None;
        {
            let Some(s) = self.cur_song_mut() else { return };
            let Some(h) = s.hits.get_mut(i) else { return };
            let before = h.clone();
            ui.heading(ts("Colpo"));
            egui::ComboBox::from_id_salt("hit_kind_edit").selected_text(h.kind.label()).show_ui(ui, |ui| {
                for k in HitKind::ALL {
                    ui.selectable_value(&mut h.kind, k, k.label());
                }
            });
            ui.horizontal(|ui| {
                ui.label(ts("Istante (s)"));
                ui.add(egui::DragValue::new(&mut h.time).speed(0.01).range(0.0..=10000.0));
            });
            ui.horizontal(|ui| {
                ui.label(ts("Durata (s)"));
                ui.add(egui::Slider::new(&mut h.duration, 0.02..=600.0).logarithmic(true).fixed_decimals(2));
            });
            let d = h.duration;
            ui.horizontal(|ui| {
                ui.label(ts("Fade in (s)"));
                ui.add(egui::Slider::new(&mut h.fade_in, 0.0..=d).fixed_decimals(2)).on_hover_text(ts("Quanto ci mette il colpo a salire, dall'inizio."));
            });
            ui.horizontal(|ui| {
                ui.label(ts("Fade out (s)"));
                ui.add(egui::Slider::new(&mut h.fade_out, 0.0..=d).fixed_decimals(2)).on_hover_text(ts("Quanto ci mette il colpo a spegnersi, prima della fine. Fade in e fade out stanno dentro la durata."));
            });
            // the fades stay inside the hit
            if h.fade_in + h.fade_out > h.duration {
                if h.fade_in != before.fade_in {
                    h.fade_out = (h.duration - h.fade_in).max(0.0);
                } else {
                    h.fade_in = (h.duration - h.fade_out).max(0.0);
                }
            }
            ui.label(match h.kind {
                HitKind::Blinder => ts("Gli accecatori sparano al massimo e poi si spengono rapidamente."),
                HitKind::Strobe => ts("Gli strobo (o i PAR, se non ci sono strobo) lampeggiano per la durata."),
                HitKind::Flash => ts("Tutti i fari fanno un flash bianco."),
                HitKind::Blackout => ts("Tutto spento per la durata: ideale per gli stacchi."),
            });
            if ui.button(ts("🗑 Elimina colpo")).clicked() {
                delete = true;
            }
            if *h != before {
                let moved = h.time != before.time;
                edit = Some((before, moved));
            }
        }
        self.edit_undo(edit.is_some(), |s| {
            if let (Some((b, _)), Some(h)) = (edit.clone(), s.hits.get_mut(i)) {
                *h = b;
            }
        });
        // the engine and the timeline need the hits in time order
        if let Some((_, true)) = edit {
            if let Some(s) = self.cur_song_mut() {
                if let Some(h) = s.hits.get(i).cloned() {
                    s.hits.sort_by(|a, b| a.time.total_cmp(&b.time));
                    if let Some(j) = s.hits.iter().position(|x| *x == h) {
                        self.sel = Sel::Hit(j);
                    }
                }
            }
        }
        if delete {
            self.delete_hit(i);
        }
    }

    fn inspect_cue(&mut self, ui: &mut egui::Ui, i: usize) {
        let rows = self.look_rows();
        let slots = self.project.look_slots();
        let ana = self.cur_song().and_then(|s| s.analysis.clone()).unwrap_or_default();
        let show_all = self.show_all_groups;
        let sync = self.project.settings.midi_sync;
        let mut delete = false;
        let mut dup: Option<bool> = None;
        let mut unlink = false;
        let mut link_to: Option<usize> = None;
        let mut jump = None;
        let mut copy_prev = false;
        let mut toggle_faders = false;
        let mut release_channels = false;
        let mut edit: Option<(Cue, (f64, String))> = None;
        let faders_on = self.show_cue_faders;
        let mut regen = false;
        {
            let Some(s) = self.cur_song_mut() else { return };
            let ncues = s.cues.len();
            let linked = s.linked_with(i);
            let others: Vec<(usize, String)> = s.cues.iter().enumerate().filter(|(j, _)| *j != i && !linked.contains(j)).map(|(j, c)| (j, format!("{} {}", j, c.name))).collect();
            let Some(c) = s.cues.get_mut(i) else { return };
            c.fix(slots);
            let before = c.clone();
            ui.heading(crate::i18n::t(&format!("Scena {i}")));
            ui.horizontal(|ui| {
                ui.label(ts("Nome"));
                ui.text_edit_singleline(&mut c.name);
            });
            ui.horizontal(|ui| {
                ui.label(ts("Inizio (s)"));
                ui.add(egui::DragValue::new(&mut c.time).speed(0.01).range(0.0..=10000.0));
                if !ana.free_time {
                    ui.label(crate::i18n::t(&format!("battuta {}", ana.bar_beat(c.time))));
                }
            });
            ui.horizontal(|ui| {
                ui.label(ts("Fade in (s)"));
                ui.add(egui::Slider::new(&mut c.fade, 0.0..=8.0).fixed_decimals(2))
                    .on_hover_text(ts("Dopo l'inizio della scena: quanto ci mette ad arrivare dalla scena precedente."));
            });
            ui.horizontal(|ui| {
                ui.label(ts("Fade out (s)"));
                ui.add(egui::Slider::new(&mut c.fade_out, 0.0..=8.0).fixed_decimals(2))
                    .on_hover_text(ts("Prima dell'inizio della scena successiva: da quando comincia a sfumare in quella. Con il fade in della successiva diventa un'unica dissolvenza incrociata. L'ultima scena sfuma al buio, finendo con l'audio."));
            });
            ui.label(
                RichText::new(if sync == MidiSync::Time {
                    ts("Sincronia MIDI a tempo: la scena non ha una nota, puoi spostarla senza riesportare il MIDI").to_string()
                } else if i <= crate::live::MAX_CUE_NOTE as usize {
                    crate::i18n::t(&format!("Nota MIDI: {} ({})", i, crate::midi::note_name(i as u8)))
                } else {
                    ts("Oltre la scena 119 non c'è nota MIDI dedicata").to_string()
                })
                .color(Color32::from_rgb(150, 200, 255)),
            );
            ui.checkbox(&mut c.dark, ts("Buio: nessuna scena"))
                .on_hover_text(ts("Da qui alla scena successiva tutto spento (i colpi funzionano lo stesso: per esempio flash nel buio). Le teste mobili si preparano già nella posizione della scena successiva, con gobo, ruota colori e prisma pronti."));
            ui.horizontal(|ui| {
                if ui.button(ts("▶ Da qui")).clicked() {
                    jump = Some(c.time);
                }
                if ui.button(ts("⧉ Duplica")).on_hover_text(ts("Una copia indipendente segue il mouse: clic sulla timeline per metterla dove vuoi, trascina per sceglierne la durata (Ctrl+D)")).clicked() {
                    dup = Some(false);
                }
                if ui
                    .button(ts("🔗 Duplica collegata"))
                    .on_hover_text(ts("Come «Duplica», ma la copia resta collegata: modificando una delle due si modificano tutte (Ctrl+Maiusc+D)"))
                    .clicked()
                {
                    dup = Some(true);
                }
                if ui.add_enabled(i > 0, egui::Button::new(ts("⇐ Copia la precedente"))).clicked() {
                    copy_prev = true;
                }
                if ui.button("🗑").on_hover_text(ts("Elimina scena")).clicked() {
                    delete = true;
                }
            });
            let _ = ncues;
            // linked scenes
            ui.horizontal_wrapped(|ui| {
                if linked.is_empty() {
                    ui.label(RichText::new(ts("Scena indipendente")).color(Color32::GRAY));
                } else {
                    let names: Vec<String> = linked.iter().map(|j| j.to_string()).collect();
                    let txt = if linked.len() == 1 {
                        t(&format!("🔗 Collegata alla scena {}: le modifiche valgono per entrambe", names[0]))
                    } else {
                        t(&format!("🔗 Collegata alle scene {}: le modifiche valgono per tutte", names.join(", ")))
                    };
                    ui.label(RichText::new(txt).color(Color32::from_rgb(120, 200, 255)));
                    if ui.small_button(ts("Scollega")).on_hover_text(ts("Questa scena diventa indipendente: tiene com'è, e da ora le sue modifiche valgono solo per lei")).clicked() {
                        unlink = true;
                    }
                }
                egui::ComboBox::from_id_salt("link_to")
                    .selected_text(ts("Collega a…"))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        ui.label(RichText::new(ts("Questa scena prende il contenuto di quella scelta e resta collegata")).size(11.0).color(Color32::GRAY));
                        for (j, name) in &others {
                            if ui.selectable_label(false, name).clicked() {
                                link_to = Some(*j);
                            }
                        }
                    })
                    .response
                    .on_hover_text(ts("Collega questa scena a un'altra: prende il suo contenuto, e da ora modificandone una si modificano tutte"));
            });
            quick_edits_ui(ui, c, &rows, Some(&mut regen));
            // advanced: DMX channels set by hand in this scene
            ui.horizontal_wrapped(|ui| {
                let on = ui
                    .add(egui::Button::selectable(faders_on, ts("🎚 Canali DMX della scena")))
                    .on_hover_text(ts("Modalità avanzata: fader dei canali DMX per questa scena. Un canale impostato a mano vince su quello che la scena dà al suo gruppo."));
                if on.clicked() {
                    toggle_faders = true;
                }
                if !c.channels.is_empty() {
                    let txt = if c.channels.len() == 1 { ts("1 canale fissato a mano").to_string() } else { t(&format!("{} canali fissati a mano", c.channels.len())) };
                    ui.label(RichText::new(txt).color(Color32::from_rgb(255, 170, 40)));
                    if ui.small_button(ts("Rilascia tutti")).on_hover_text(ts("Tutti i canali di questa scena tornano a seguire i gruppi")).clicked() {
                        release_channels = true;
                    }
                }
            });
            ui.separator();
            if c.dark {
                ui.label(RichText::new(ts("Tutto spento fino alla scena successiva: le teste mobili si preparano per quella.")).color(Color32::GRAY));
            }
            let key = c.time.to_bits();
            groups_ui(ui, c, &rows, show_all, key);
            if *c != before {
                edit = Some((before, (c.time, c.name.clone())));
            }
        }
        self.edit_undo(edit.is_some(), |s| {
            if let (Some((b, _)), Some(c)) = (edit.clone(), s.cues.get_mut(i)) {
                *c = b;
            }
        });
        // the engine, the timeline and the MIDI notes need the scenes in time order
        if let Some((_, (time, name))) = &edit {
            if let Some(s) = self.cur_song_mut() {
                // the linked scenes get the change
                s.sync_link(i);
                s.cues.sort_by(|a, b| a.time.total_cmp(&b.time));
                if let Some(j) = s.cues.iter().position(|c| c.time == *time && c.name == *name) {
                    self.sel = Sel::Cue(j);
                }
            }
        }
        ui.checkbox(&mut self.show_all_groups, ts("Mostra anche i gruppi senza fari"));
        if toggle_faders {
            self.show_cue_faders = !self.show_cue_faders;
        }
        if release_channels {
            self.push_undo();
            if let Some(s) = self.cur_song_mut() {
                if let Some(c) = s.cues.get_mut(i) {
                    c.channels.clear();
                }
                s.sync_link(i);
            }
        }
        if let Some(t) = jump {
            self.seek(t);
            self.play();
        }
        if copy_prev {
            self.push_undo();
            if let Some(s) = self.cur_song_mut() {
                if i > 0 && i < s.cues.len() {
                    s.cues[i].looks = s.cues[i - 1].looks.clone();
                    s.cues[i].channels = s.cues[i - 1].channels.clone();
                    s.sync_link(i);
                }
            }
        }
        if regen {
            let layout = autoshow::Layout::of(&self.project, &self.catalog);
            let salt = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
            self.push_undo();
            if let Some(s) = self.cur_song_mut() {
                if let Some(t) = s.cues.get(i).map(|c| c.time) {
                    let looks = autoshow::scene_looks(s, &layout, t, salt);
                    s.cues[i].looks = looks;
                    s.sync_link(i);
                }
            }
        }
        if let Some(linked) = dup {
            self.duplicate_selection(linked);
        }
        if unlink {
            self.push_undo();
            if let Some(s) = self.cur_song_mut() {
                s.unlink(i);
            }
        }
        if let Some(j) = link_to {
            self.push_undo();
            if let Some(s) = self.cur_song_mut() {
                s.link_to(i, j);
            }
        }
        if delete {
            self.delete_cue(i);
        }
    }

}

/// What the editor of the looks of a scene needs to know about the rig.
pub struct LookRows {
    groups: Vec<GroupRow>,
    /// Saved positions: (id, name).
    pos_names: Vec<(u32, String)>,
    /// Groups that have lights, and are not only for hits (blinders, strobes).
    lit: Vec<usize>,
}

impl App {
    pub fn look_rows(&self) -> LookRows {
        let groups: Vec<GroupRow> = self
            .project
            .groups
            .iter()
            .map(|g| {
                let members: Vec<&FixtureInstance> = self.project.fixtures.iter().filter(|f| f.group == g.id).collect();
                let moving = members.iter().any(|f| self.project.def(&self.catalog, &f.def_id).map(|d| d.kind.is_moving()).unwrap_or(false));
                let positions = self
                    .project
                    .positions
                    .iter()
                    .filter(|p| members.iter().any(|f| p.aim(f.id).is_some()))
                    .map(|p| (p.id, p.name.clone()))
                    .collect();
                let gobos = members.iter().find_map(|f| Some(self.project.def(&self.catalog, &f.def_id)?.gobo_choices()).filter(|c| !c.is_empty())).unwrap_or_default().into_iter().map(|c| c.name).collect();
                let wheel = members.iter().filter_map(|f| self.project.def(&self.catalog, &f.def_id)).find(|d| !d.color_wheel.is_empty() && !d.has_rgb()).map(|d| d.color_wheel.iter().map(|s| s.color).collect::<Vec<_>>()).unwrap_or_default();
                let defs: Vec<&FixtureDef> = members.iter().filter_map(|f| self.project.def(&self.catalog, &f.def_id)).collect();
                let prism = (defs.iter().any(|d| d.has_prism()), defs.iter().any(|d| d.prism_rotates()));
                GroupRow { id: g.id, name: g.label(), count: members.len(), moving, positions, gobos, wheel, prism, tilt_range: tilt_range(&defs), scenes: g.scenes }
            })
            .collect();
        let pos_names: Vec<(u32, String)> = self.project.positions.iter().map(|p| (p.id, p.name.clone())).collect();
        // groups that have lights, and are not only for hits (blinders, strobes) nor automatic
        let lit: Vec<usize> = self
            .project
            .groups
            .iter()
            .filter(|g| !matches!(g.kind, GroupKind::Blinders | GroupKind::Strobes) && !g.scenes.is_auto() && self.project.fixtures.iter().any(|f| f.group == g.id))
            .map(|g| g.id as usize)
            .collect();
        LookRows { groups, pos_names, lit }
    }
}

/// Edits of the whole scene at once: everything on or off, a new proposal of the generator
/// (`regen`, when there is one) and one colour for all the groups.
pub fn quick_edits_ui(ui: &mut egui::Ui, c: &mut Cue, rows: &LookRows, regen: Option<&mut bool>) {
        // quick edits of the whole scene
        if !c.dark {
            ui.horizontal_wrapped(|ui| {
                if ui.button(ts("Accendi tutto")).on_hover_text(ts("Tutti i gruppi al 100% (accecatori e strobo restano ai colpi)")).clicked() {
                    for &g in &rows.lit {
                        if let Some(l) = c.looks.get_mut(g) {
                            l.intensity = 1.0;
                        }
                    }
                }
                if ui.button(ts("Spegni tutto")).clicked() {
                    for l in c.looks.iter_mut() {
                        l.intensity = 0.0;
                    }
                }
                if let Some(regen) = regen {
                    if ui.button(ts("✨ Rigenera")).on_hover_text(ts("Nuova proposta del generatore per questa scena, secondo la parte del brano (ogni clic una variante)")).clicked() {
                        *regen = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(ts("Un colore per tutti:")).color(Color32::GRAY));
                for col in [[255, 0, 0], [255, 110, 0], [255, 200, 0], [0, 255, 60], [0, 230, 170], [0, 200, 255], [0, 40, 255], [120, 0, 255], [255, 0, 160], [255, 255, 255]] {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                    ui.painter().rect_filled(r, 3.0, Color32::from_rgb(col[0], col[1], col[2]));
                    if resp.on_hover_text(ts("Dà questo colore a tutti i gruppi della scena")).clicked() {
                        for &g in &rows.lit {
                            if let Some(l) = c.looks.get_mut(g) {
                                l.colors = vec![col];
                            }
                        }
                    }
                }
            });
        }
}

/// The look of every group of a scene (colours, effect, gobo, prism, position, movement…).
/// `key` tells this scene apart from the others (for the confirmations).
pub fn groups_ui(ui: &mut egui::Ui, c: &mut Cue, rows: &LookRows, show_all: bool, key: u64) {
        let dark = c.dark;
        for GroupRow { id: gid, name: gname, count, moving, positions, gobos, wheel, prism, tilt_range, scenes } in rows.groups.iter().filter(|_| !dark) {
            if *count == 0 && !show_all {
                continue;
            }
            if scenes.is_auto() {
                ui.label(RichText::new(crate::i18n::t(&format!("{}  ({} fari) — {}", gname, count, scenes.label()))).color(Color32::GRAY))
                    .on_hover_text(ts("Prende la luce dagli altri gruppi della scena. Per programmarlo scena per scena: Fari e palco › Gruppi › Nelle scene › Programmato."));
                continue;
            }
            let Some(look) = c.looks.get_mut(*gid as usize) else { continue };
            let col = look.colors.first().copied().unwrap_or([255, 255, 255]);
            let title = RichText::new(crate::i18n::t(&format!("{}  ({} fari) — {}%", gname, count, (look.intensity * 100.0) as i32))).color(if look.intensity > 0.01 {
                c32(col)
            } else {
                Color32::GRAY
            });
            let g = gid;
            egui::CollapsingHeader::new(title).id_salt(("grp", *g)).default_open(look.intensity > 0.0 && *count > 0).show(ui, |ui| {
                // reset of the group, after a second confirmation
                let ask = egui::Id::new(("reset_grp", key, *g));
                let asking = ui.data(|d| d.get_temp::<bool>(ask)).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.label(ts("Intensità"));
                    ui.add(egui::Slider::new(&mut look.intensity, 0.0..=1.0).fixed_decimals(2));
                    if !asking && ui.small_button("⟲").on_hover_text(ts("Reimposta il gruppo: tutti i valori al predefinito, gruppo spento")).clicked() {
                        ui.data_mut(|d| d.insert_temp(ask, true));
                    }
                });
                if asking {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ts("Reimpostare e spegnere questo gruppo?")).color(Color32::from_rgb(255, 190, 90)));
                        if ui.button(ts("Sì, reimposta")).clicked() {
                            *look = GroupLook::default();
                            ui.data_mut(|d| d.remove::<bool>(ask));
                        }
                        if ui.button(ts("Annulla")).clicked() {
                            ui.data_mut(|d| d.remove::<bool>(ask));
                        }
                    });
                }
                if wheel.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(ts("Colori"));
                        let mut remove = None;
                        let n = look.colors.len();
                        for (k, c) in look.colors.iter_mut().enumerate() {
                            ui.color_edit_button_srgb(c);
                            if n > 1 && ui.small_button("×").clicked() {
                                remove = Some(k);
                            }
                        }
                        if let Some(k) = remove {
                            look.colors.remove(k);
                        }
                        if look.colors.len() < 6 && ui.small_button("+").clicked() {
                            let last = *look.colors.last().unwrap_or(&[255, 255, 255]);
                            look.colors.push(last);
                        }
                    });
                }
                // the colours to pick from: the swatches, or the wheel of the group's spots
                let palette: &[[u8; 3]] = if wheel.is_empty() { &SWATCHES } else { wheel };
                ui.horizontal_wrapped(|ui| {
                    if !wheel.is_empty() {
                        ui.label(ts("Colori della ruota"));
                    }
                    for sw in palette.iter().copied() {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                        ui.painter().rect_filled(r, 3.0, c32(sw));
                        if look.colors.contains(&sw) && !wheel.is_empty() {
                            ui.painter().rect_stroke(r.expand(1.0), 3.0, egui::Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Outside);
                        }
                        if resp.on_hover_text(ts("Clic: usa questo colore · Maiusc+clic: aggiungi")).clicked() {
                            if ui.input(|i| i.modifiers.shift) {
                                if !look.colors.contains(&sw) {
                                    look.colors.push(sw);
                                }
                            } else {
                                look.colors = vec![sw];
                            }
                        }
                    }
                });
                if look.colors.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label(ts("Distribuzione colori"));
                        egui::ComboBox::from_id_salt(("cspread", *g)).selected_text(look.color_spread.label()).width(150.0).show_ui(ui, |ui| {
                            for s in ColorSpread::ALL {
                                ui.selectable_value(&mut look.color_spread, s, s.label());
                            }
                        })
                        .response
                        .on_hover_text(ts("Come i colori vanno ai fari del gruppo, da sinistra a destra: tutti il primo colore, uno dopo l'altro, o simmetrici (esterni col primo colore, interni col secondo)"));
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(ts("Effetto"));
                    egui::ComboBox::from_id_salt(("eff", *g)).selected_text(look.effect.label()).width(150.0).show_ui(ui, |ui| {
                        for e in Effect::ALL {
                            ui.selectable_value(&mut look.effect, e, e.label());
                        }
                    });
                });
                if !matches!(look.effect, Effect::Static | Effect::Off | Effect::Kick | Effect::Snare | Effect::Sparkle) {
                    ui.horizontal(|ui| {
                        ui.label(ts("Velocità"));
                        rate_combo(ui, ("rate", *g), &mut look.rate, &RATES);
                    });
                }
                if *moving || show_all {
                    if !gobos.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(ts("Gobo"));
                            let cur = match look.gobo {
                                Some(k) => gobos[k as usize % gobos.len()].clone(),
                                None => ts("— non gestito —").to_string(),
                            };
                            egui::ComboBox::from_id_salt(("gobo", *g)).selected_text(cur).width(150.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut look.gobo, None, ts("— non gestito —"));
                                for (n, name) in gobos.iter().enumerate() {
                                    let sel = look.gobo.map(|k| k as usize % gobos.len() == n).unwrap_or(false);
                                    if ui.selectable_label(sel, name).clicked() {
                                        look.gobo = Some(n as u32);
                                    }
                                }
                            })
                            .response
                            .on_hover_text(ts("Gobo fisso della ruota dei fari del gruppo (o fascio aperto). I generatori ne scelgono uno a caso per ogni scena. «Non gestito»: il canale resta al valore di riposo."));
                        });
                    }
                    if prism.0 {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut look.prism, ts("Prisma")).on_hover_text(ts("Inserisce il prisma dei fari del gruppo che ce l'hanno (il fascio si moltiplica)."));
                            if look.prism && prism.1 {
                                ui.label(ts("Rotazione"));
                                ui.add(egui::Slider::new(&mut look.prism_rotate, 0.0..=1.0).fixed_decimals(2).custom_formatter(|v, _| if v <= 0.0 { ts("ferma").to_string() } else { format!("{:.0}%", v * 100.0) }))
                                    .on_hover_text(ts("Velocità di rotazione del prisma: 0 = fermo."));
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(ts("Posizione"));
                        let free = ts("— libera —");
                        let cur = look.position.and_then(|id| rows.pos_names.iter().find(|p| p.0 == id)).map(|p| p.1.clone()).unwrap_or_else(|| free.to_string());
                        egui::ComboBox::from_id_salt(("pos", *g))
                            .selected_text(cur)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut look.position, None, free);
                                for (pid, pname) in positions {
                                    ui.selectable_value(&mut look.position, Some(*pid), pname);
                                }
                            })
                            .response
                            .on_hover_text(ts("Posizione salvata in «Fari e palco ▸ 🎯 Posizioni» (es. «Cantante»): le teste puntano lì; il movimento scelto si fa attorno a quel punto."));
                    });
                    if positions.is_empty() && look.position.is_none() {
                        ui.label(RichText::new(ts("Nessuna posizione per queste teste: creale in «Fari e palco ▸ 🎯 Posizioni».")).size(10.5).color(Color32::GRAY));
                    }
                    ui.horizontal(|ui| {
                        ui.label(ts("Movimento"));
                        egui::ComboBox::from_id_salt(("mv", *g)).selected_text(look.movement.label()).width(150.0).show_ui(ui, |ui| {
                            for m in Movement::ALL {
                                ui.selectable_value(&mut look.movement, m, m.label());
                            }
                        });
                    });
                    if look.movement != Movement::Still {
                        ui.horizontal(|ui| {
                            ui.label(ts("Ampiezza"));
                            ui.add(egui::Slider::new(&mut look.move_size, 0.0..=1.0).fixed_decimals(2));
                        });
                        ui.horizontal(|ui| {
                            ui.label(ts("Ciclo"));
                            rate_combo(ui, ("mrate", *g), &mut look.move_rate, &MOVE_RATES);
                        });
                    }
                    // with a position the pan and the tilt come from it
                    if look.position.is_none() {
                        ui.horizontal(|ui| {
                            ui.label(ts("Pan"));
                            ui.add(egui::Slider::new(&mut look.pan, -180.0..=180.0).suffix("°").clamping(egui::SliderClamping::Edits))
                                .on_hover_text(ts("Direzione delle teste sul palco: 0° = verso il pubblico, ±90° = di lato, ±180° = verso il fondo"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(ts("Tilt"));
                            // shown as 0 = level towards the audience, 90 = vertical, more = backwards
                            let mut el = 90.0 - look.tilt;
                            let r = ui
                                .add(egui::Slider::new(&mut el, tilt_range.0..=tilt_range.1).suffix("°").clamping(egui::SliderClamping::Edits))
                                .on_hover_text(ts("0° = fascio orizzontale verso il pubblico, 90° = verticale, oltre 90° verso il fondo; sotto 0° verso terra davanti (fin dove arrivano le teste del gruppo). Per le teste appese 90° = in giù."));
                            if r.changed() {
                                look.tilt = 90.0 - el;
                            }
                        });
                    }
                    if look.movement != Movement::Still || (look.pan != 0.0 && look.position.is_none()) {
                        ui.checkbox(&mut look.mirror, ts("⇋ Specchia sinistra / destra"))
                            .on_hover_text(ts("Le teste a sinistra del palco fanno lo stesso movimento (e lo stesso pan) ma a specchio (es. cerchio verso sinistra mentre a destra va verso destra)"));
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(ts("Sfasamento"));
                    ui.add(egui::Slider::new(&mut look.spread, 0.0..=1.0).fixed_decimals(2));
                });
                ui.horizontal(|ui| {
                    ui.label(ts("Strobo"));
                    ui.add(egui::Slider::new(&mut look.strobe, 0.0..=1.0).fixed_decimals(2));
                });
            });
        }
}
