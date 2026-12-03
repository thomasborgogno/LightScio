//! "Posizioni" panel of the rig tab: named positions of the moving heads
//! ("Cantante", "Chitarrista", "X in aria"…), valid for the whole show. The
//! heads are aimed with a click on the 2.5D stage and fine-tuned by hand;
//! the scenes recall a position for a group (never the automatic generators).

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use crate::ui::stage;
use egui::{Color32, RichText};

/// Pan / tilt step of the nudge buttons (degrees).
const NUDGE: f32 = 2.0;

impl App {
    pub fn positions_panel(&mut self, ctx: &egui::Context) {
        if !self.show_positions {
            return;
        }
        egui::TopBottomPanel::bottom("positions_panel").resizable(true).default_height(260.0).height_range(170.0..=640.0).show(ctx, |ui| self.positions_ui(ui));
    }

    fn moving_ids(&self) -> Vec<u32> {
        self.project
            .fixtures
            .iter()
            .filter(|f| self.project.def(&self.catalog, &f.def_id).map(|d| d.kind.is_moving()).unwrap_or(false))
            .map(|f| f.id)
            .collect()
    }

    fn pos_index(&self) -> Option<usize> {
        self.pos_sel.and_then(|id| self.project.positions.iter().position(|p| p.id == id))
    }

    /// Heads that a click or the nudge buttons move: the selected moving heads,
    /// or (none selected) every head of the position.
    fn pos_targets(&self) -> Vec<u32> {
        let sel: Vec<u32> = self.moving_ids().into_iter().filter(|id| self.sel_set.contains(id)).collect();
        if !sel.is_empty() {
            return sel;
        }
        self.pos_index().map(|i| self.project.positions[i].aims.iter().map(|a| a.fixture).collect()).unwrap_or_default()
    }

    /// Aimed points of the position being edited, to draw on the stage.
    pub fn position_marks(&self) -> Vec<[f32; 3]> {
        let mut v: Vec<[f32; 3]> = vec![];
        if let Some(i) = self.pos_index() {
            for t in self.project.positions[i].aims.iter().filter_map(|a| a.target) {
                if !v.iter().any(|x| (x[0] - t[0]).abs() + (x[1] - t[1]).abs() + (x[2] - t[2]).abs() < 0.05) {
                    v.push(t);
                }
            }
        }
        v
    }

    /// Point the heads of the position (see `pos_targets`) at a point on stage.
    pub fn aim_position_at(&mut self, target: [f32; 3]) {
        let Some(pi) = self.pos_index() else { return };
        let ids = self.pos_targets();
        for id in &ids {
            let Some(f) = self.project.fixtures.iter().find(|f| f.id == *id) else { continue };
            let (pan, tilt) = stage::aim_at(f, target);
            let aims = &mut self.project.positions[pi].aims;
            match aims.iter_mut().find(|a| a.fixture == *id) {
                Some(a) => {
                    a.pan = pan;
                    a.tilt = tilt;
                    a.target = Some(target);
                }
                None => aims.push(Aim { fixture: *id, pan, tilt, target: Some(target) }),
            }
        }
        self.status = t(&format!("{} teste puntate su x {:.1} m, profondità {:.1} m, altezza {:.1} m", ids.len(), target[0], target[1], target[2]));
    }

    /// Where new heads of a position point first: the position's first aimed
    /// point, else the middle of the stage.
    fn default_target(&self, pi: Option<usize>) -> [f32; 3] {
        pi.and_then(|i| self.project.positions[i].aims.iter().find_map(|a| a.target))
            .unwrap_or([0.0, self.project.stage.depth * 0.5, self.pos_height])
    }

    fn add_heads(&mut self, pi: usize, ids: &[u32]) {
        let target = self.default_target(Some(pi));
        for id in ids {
            if self.project.positions[pi].aim(*id).is_some() {
                continue;
            }
            let Some(f) = self.project.fixtures.iter().find(|f| f.id == *id) else { continue };
            let (pan, tilt) = stage::aim_at(f, target);
            self.project.positions[pi].aims.push(Aim { fixture: *id, pan, tilt, target: Some(target) });
        }
    }

    /// The position being edited is shown on stage (and on the DMX output),
    /// over the show, while the panel is open in the rig tab.
    pub fn sync_aim_preview(&mut self) {
        // the search of the mounting of the heads ends when they are no longer selected
        // (the one of the web app goes on whatever the window shows)
        if self.calib.as_ref().is_some_and(|c| !c.from_web && (self.tab != Tab::Rig || !c.ids.iter().all(|i| self.sel_set.contains(i) || self.sel_fixture == Some(*i)))) {
            self.calib_cancel();
        }
        let preview = if let Some(c) = self.calib.as_ref().filter(|c| c.from_web || self.tab == Tab::Rig) {
            // the head at its own pan 0 (step 1) or +90° (step 2), tilted by 45°, lit
            let head_pan = if c.step == 1 { 0.0 } else { 90.0 };
            let aims = self.project.fixtures.iter().filter(|f| c.ids.contains(&f.id)).map(|f| (f.id, crate::engine::from_head(f, head_pan, 0.0).0, 45.0)).collect::<Vec<_>>();
            Some((aims, true))
        } else if self.tab == Tab::Rig && self.show_positions {
            self.pos_index().map(|i| (self.project.positions[i].aims.iter().map(|a| (a.fixture, a.pan, a.tilt)).collect::<Vec<_>>(), self.pos_light))
        } else {
            None
        };
        if preview != self.aim_sent {
            if let Ok(mut s) = self.shared.lock() {
                s.aim_preview = preview.clone();
            }
            self.aim_sent = preview;
        }
    }

    fn positions_ui(&mut self, ui: &mut egui::Ui) {
        ui.set_min_height(ui.available_height());
        if self.pos_index().is_none() {
            self.pos_sel = self.project.positions.first().map(|p| p.id);
        }
        let moving = self.moving_ids();
        let sel_moving: Vec<u32> = moving.iter().copied().filter(|id| self.sel_set.contains(id)).collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(ts("🎯 Posizioni delle teste mobili")).strong().size(15.0));
            ui.label(RichText::new(ts("Valgono per tutto lo show: nelle scene si richiamano dal gruppo (voce «Posizione»).")).size(11.0).color(Color32::GRAY));
        });
        if moving.is_empty() {
            ui.label(RichText::new(ts("Sul palco non ci sono teste mobili.")).color(Color32::GRAY));
            return;
        }
        let mut new_pos = false;
        let mut dup = false;
        let mut delete = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(230.0);
                egui::ScrollArea::vertical().id_salt("pos_list").max_height((ui.available_height() - 34.0).max(60.0)).auto_shrink([false, true]).show(ui, |ui| {
                    if self.project.positions.is_empty() {
                        ui.label(RichText::new(ts("Nessuna posizione. Seleziona le teste (o nessuna, per usarle tutte) e premi «➕ Nuova».")).size(11.0).color(Color32::GRAY));
                    }
                    for p in &self.project.positions {
                        let txt = t(&format!("{}  ({} teste)", p.name, p.aims.len()));
                        if ui.selectable_label(self.pos_sel == Some(p.id), txt).clicked() {
                            self.pos_sel = Some(p.id);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    new_pos = ui.button(ts("➕ Nuova")).on_hover_text(ts("Nuova posizione con le teste selezionate (se nessuna è selezionata, tutte)")).clicked();
                    let has = self.pos_index().is_some();
                    dup = ui.add_enabled(has, egui::Button::new(ts("⧉"))).on_hover_text(ts("Duplica la posizione")).clicked();
                    delete = ui.add_enabled(has, egui::Button::new("🗑")).on_hover_text(ts("Elimina la posizione (le scene che la usano tornano al movimento libero)")).clicked();
                });
            });
            ui.separator();
            ui.vertical(|ui| self.position_editor(ui, &sel_moving));
        });
        if new_pos {
            let ids = if sel_moving.is_empty() { moving.clone() } else { sel_moving.clone() };
            let id = self.project.new_position_id();
            self.project.positions.push(AimPosition { id, name: t(&format!("Posizione {}", id)), aims: vec![] });
            let pi = self.project.positions.len() - 1;
            self.add_heads(pi, &ids);
            self.pos_sel = Some(id);
            self.status = ts("Posizione creata: dalle un nome e clicca sul palco dove devono puntare le teste.").into();
        }
        if let (true, Some(i)) = (dup, self.pos_index()) {
            let mut p = self.project.positions[i].clone();
            p.id = self.project.new_position_id();
            p.name = t(&format!("{} (copia)", p.name));
            self.pos_sel = Some(p.id);
            self.project.positions.push(p);
        }
        if let (true, Some(i)) = (delete, self.pos_index()) {
            let id = self.project.positions.remove(i).id;
            for s in &mut self.project.songs {
                for c in &mut s.cues {
                    for l in &mut c.looks {
                        if l.position == Some(id) {
                            l.position = None;
                        }
                    }
                }
            }
            self.pos_sel = None;
        }
    }

    fn position_editor(&mut self, ui: &mut egui::Ui, sel_moving: &[u32]) {
        let Some(pi) = self.pos_index() else {
            ui.label(RichText::new(ts("Crea o scegli una posizione.")).color(Color32::GRAY));
            return;
        };
        let groups: Vec<(u32, String, Vec<u32>)> = {
            let moving = self.moving_ids();
            self.project
                .groups
                .iter()
                .map(|g| (g.id, g.label(), self.project.fixtures.iter().filter(|f| f.group == g.id && moving.contains(&f.id)).map(|f| f.id).collect::<Vec<_>>()))
                .filter(|g| !g.2.is_empty())
                .collect()
        };
        let mut add: Vec<u32> = vec![];
        let mut remove: Vec<u32> = vec![];
        let mut nudge = (0.0f32, 0.0f32);
        let mut select: Option<(u32, bool)> = None;
        let targets = self.pos_targets();
        ui.horizontal_wrapped(|ui| {
            ui.label(ts("Nome"));
            ui.add(egui::TextEdit::singleline(&mut self.project.positions[pi].name).desired_width(170.0));
            ui.checkbox(&mut self.pos_light, ts("💡 Accendi le teste")).on_hover_text(ts("Mentre modifichi, le teste della posizione si accendono in bianco (anche sull'uscita DMX) per vedere dove puntano"));
            ui.label(ts("Altezza del punto"));
            ui.add(egui::DragValue::new(&mut self.pos_height).range(0.0..=6.0).speed(0.05).suffix(ts(" m")))
                .on_hover_text(ts("Clic sul pavimento: le teste puntano a questa altezza sopra il punto cliccato (0 = pavimento, 1,2 ≈ busto di chi suona). Clic sul fondale: puntano lì."));
        });
        ui.horizontal_wrapped(|ui| {
            let missing: Vec<u32> = sel_moving.iter().copied().filter(|id| self.project.positions[pi].aim(*id).is_none()).collect();
            if ui.add_enabled(!missing.is_empty(), egui::Button::new(ts("➕ Aggiungi i selezionati"))).clicked() {
                add = missing;
            }
            let present: Vec<u32> = sel_moving.iter().copied().filter(|id| self.project.positions[pi].aim(*id).is_some()).collect();
            if ui.add_enabled(!present.is_empty(), egui::Button::new(ts("➖ Togli i selezionati"))).clicked() {
                remove = present;
            }
            egui::ComboBox::from_id_salt("pos_add_group").selected_text(ts("Aggiungi un gruppo…")).width(170.0).show_ui(ui, |ui| {
                for (_, name, ids) in &groups {
                    if ui.selectable_label(false, t(&format!("{} ({} teste)", name, ids.len()))).clicked() {
                        add = ids.clone();
                    }
                }
            });
            if ui.add_enabled(!self.sel_set.is_empty(), egui::Button::new(ts("Nessuna selezione"))).on_hover_text(ts("Deseleziona: clic e frecce muovono tutte le teste della posizione")).clicked() {
                self.sel_set.clear();
                self.sel_fixture = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let n = targets.iter().filter(|id| self.project.positions[pi].aim(**id).is_some()).count();
            ui.label(RichText::new(t(&format!("Ritocco di {} teste:", n))).color(Color32::from_rgb(255, 200, 100)));
            if ui.button("◀ Pan").clicked() {
                nudge.0 = -NUDGE;
            }
            if ui.button("Pan ▶").clicked() {
                nudge.0 = NUDGE;
            }
            if ui.button("▲ Tilt").on_hover_text(ts("Verso il fondo")).clicked() {
                nudge.1 = -NUDGE;
            }
            if ui.button("▼ Tilt").on_hover_text(ts("Verso il pubblico")).clicked() {
                nudge.1 = NUDGE;
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("pos_aims").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("pos_aims_grid").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new(ts("Testa")).strong());
                ui.label(RichText::new(ts("Pan")).strong());
                ui.label(RichText::new(ts("Tilt")).strong());
                ui.label(RichText::new(ts("Punta su")).strong());
                ui.label("");
                ui.end_row();
                let names: Vec<(u32, String, f32, f32)> = self
                    .project
                    .fixtures
                    .iter()
                    .map(|f| {
                        let d = self.project.def(&self.catalog, &f.def_id);
                        (f.id, f.name.clone(), d.map(|d| d.pan_range).unwrap_or(540.0), d.map(|d| d.tilt_range).unwrap_or(270.0))
                    })
                    .collect();
                let sel = self.sel_set.clone();
                for a in self.project.positions[pi].aims.iter_mut() {
                    let Some((_, name, pr, tr)) = names.iter().find(|n| n.0 == a.fixture) else { continue };
                    if ui.selectable_label(sel.contains(&a.fixture), name).on_hover_text(ts("Clic: seleziona · Ctrl+clic: aggiungi alla selezione")).clicked() {
                        select = Some((a.fixture, ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift)));
                    }
                    let p = ui.add(egui::DragValue::new(&mut a.pan).range(-pr / 2.0..=pr / 2.0).speed(0.5).max_decimals(1).suffix("°"));
                    let tl = ui.add(egui::DragValue::new(&mut a.tilt).range(-tr / 2.0..=tr / 2.0).speed(0.5).max_decimals(1).suffix("°"));
                    if p.changed() || tl.changed() {
                        // fine-tuned by hand: no longer exactly on the clicked point
                        a.target = None;
                    }
                    ui.label(match a.target {
                        Some(t) => crate::i18n::t(&format!("x {:.1} · prof. {:.1} · h {:.1} m", t[0], t[1], t[2])),
                        None => ts("regolata a mano").to_string(),
                    });
                    if ui.small_button("✕").on_hover_text(ts("Togli dalla posizione")).clicked() {
                        remove.push(a.fixture);
                    }
                    ui.end_row();
                }
            });
        });
        if !add.is_empty() {
            self.add_heads(pi, &add);
        }
        if !remove.is_empty() {
            self.project.positions[pi].aims.retain(|a| !remove.contains(&a.fixture));
        }
        if nudge != (0.0, 0.0) {
            for a in self.project.positions[pi].aims.iter_mut().filter(|a| targets.contains(&a.fixture)) {
                a.pan += nudge.0;
                a.tilt += nudge.1;
                a.target = None;
            }
        }
        if let Some((id, additive)) = select {
            self.select_fixture(id, additive);
        }
    }
}
