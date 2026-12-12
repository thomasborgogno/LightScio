//! "Fari e palco" tab: the stage (patch, 2D plan, 2.5D view), the list of lights with
//! their properties and groups, adding lights and giving them another model.
//! The catalog on the left is in `catalog.rs`.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use crate::ui::stage;
use egui::{vec2, Color32, RichText};
use std::time::Instant;

/// "Replace with the model picked in the catalog" button, shown when that model
/// differs from the current one (`current`: the model when all selected share it).
fn replace_button(ui: &mut egui::Ui, picked: Option<&FixtureDef>, current: Option<&FixtureDef>) -> bool {
    let Some(p) = picked else { return false };
    if current == Some(p) {
        return false;
    }
    ui.add(egui::Button::new(t(&format!("🔁 Sostituisci modello con «{}»", p.name))).wrap())
        .on_hover_text(ts("Usa il modello scelto nel catalogo a sinistra (anche dalla libreria fixture o da quella locale). Lo show resta uguale: i canali impostati a mano nelle scene passano ai canali equivalenti del nuovo modello."))
        .clicked()
}

/// "Centro del pan": where a head points at the centre of its pan. `mixed` when the
/// selected heads differ. True when changed.
fn pan_home_combo(ui: &mut egui::Ui, salt: &str, home: &mut PanHome, mixed: bool) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt)
        .width(200.0)
        .selected_text(if mixed { ts("(misto)") } else { home.label() })
        .show_ui(ui, |ui| {
            for d in PanHome::ALL {
                changed |= ui.selectable_value(home, d, d.label()).clicked();
            }
        })
        .response
        .on_hover_text(ts("Dove punta la testa con il pan al centro, vista dal pubblico. Dipende da come è montata: col display verso il pubblico, di solito punta di lato. «Trova orientamento» te lo fa scoprire."));
    changed
}

const HOME_HINT: &str = "Lo show, l'anteprima e le posizioni parlano di direzioni sul palco: questi valori servono solo a tradurle nel pan e tilt della testa sull'uscita DMX.";

impl App {
    /// Start the search of the orientation of moving heads (`from_web`: asked by the control web app).
    pub fn calib_start(&mut self, ids: Vec<u32>, from_web: bool) {
        let before = self.project.fixtures.iter().filter(|f| ids.contains(&f.id)).map(|f| (f.id, f.pan_home, f.pan_invert)).collect();
        self.calib = Some(Calib { ids, step: 1, retry: false, from_web, before });
    }

    /// Stop the search and put back how the heads were.
    pub fn calib_cancel(&mut self) {
        if let Some(c) = self.calib.take() {
            for (id, home, inv) in c.before {
                if let Some(f) = self.project.fixtures.iter_mut().find(|f| f.id == id) {
                    (f.pan_home, f.pan_invert) = (home, inv);
                }
            }
        }
    }

    /// Where the heads point now. Step 1 gives the centre of the pan, step 2 whether the pan
    /// is inverted. True when the search is over.
    pub fn calib_answer(&mut self, a: PanHome) -> bool {
        let Some(c) = self.calib.as_mut() else { return false };
        let ids = c.ids.clone();
        if c.step == 1 {
            (c.step, c.retry) = (2, false);
            for f in self.project.fixtures.iter_mut().filter(|f| ids.contains(&f.id)) {
                f.pan_home = a;
            }
            return false;
        }
        let home = self.project.fixtures.iter().find(|f| ids.contains(&f.id)).map(|f| f.pan_home).unwrap_or_default();
        if a != home.quarter(true) && a != home.quarter(false) {
            c.retry = true;
            return false;
        }
        for f in self.project.fixtures.iter_mut().filter(|f| ids.contains(&f.id)) {
            f.pan_invert = a == home.quarter(false);
        }
        self.calib = None;
        self.push_project();
        true
    }

    /// "Trova orientamento": the selected moving heads light up at the centre of their
    /// pan, then a quarter turned, and the user says where they point.
    fn calib_ui(&mut self, ui: &mut egui::Ui, ids: Vec<u32>) {
        let Some(c) = &self.calib else {
            if ui
                .button(ts("🧭 Trova orientamento…"))
                .on_hover_text(ts("Le teste selezionate si accendono e si muovono (anche sull'uscita DMX): tu dici dove puntano, e centro del pan e pan invertito si impostano da soli"))
                .clicked()
            {
                self.calib_start(ids, false);
            }
            return;
        };
        if c.from_web {
            ui.label(RichText::new(ts("Orientamento in corso dal telefono…")).color(Color32::GRAY));
            return;
        }
        let (step, retry) = (c.step, c.retry);
        let mut answer = None;
        let mut cancel = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(
                RichText::new(if step == 1 {
                    ts("Orientamento 1/2 — le teste sono al centro del pan, inclinate e accese. Dove puntano, viste dal pubblico?")
                } else {
                    ts("Orientamento 2/2 — ora il pan ha girato di un quarto. Dove puntano adesso?")
                })
                .strong(),
            );
            if retry {
                ui.label(RichText::new(ts("Dovrebbero aver girato di un quarto, a destra o a sinistra di prima. Riprova, o controlla l'estensione del pan del modello.")).color(Color32::from_rgb(255, 170, 60)));
            }
            ui.horizontal_wrapped(|ui| {
                for d in PanHome::ALL {
                    if ui.button(d.label()).clicked() {
                        answer = Some(d);
                    }
                }
                cancel = ui.button(ts("Annulla")).clicked();
            });
        });
        if cancel {
            self.calib_cancel();
        } else if let Some(a) = answer {
            if self.calib_answer(a) {
                self.status = ts("Orientamento delle teste trovato: lo show ora punta dove deve. Salva il progetto per ricordarlo.").into();
            }
        }
    }

    pub fn select_fixture(&mut self, id: u32, additive: bool) {
        if additive {
            if !self.sel_set.remove(&id) {
                self.sel_set.insert(id);
                self.sel_fixture = Some(id);
            } else if self.sel_fixture == Some(id) {
                self.sel_fixture = self.sel_set.iter().next().copied();
            }
        } else {
            self.sel_set.clear();
            self.sel_set.insert(id);
            self.sel_fixture = Some(id);
        }
    }

    fn place_new(&self, kind: FixtureKind, k: usize, n: usize) -> (f32, f32, f32, bool, f32) {
        let st = &self.project.stage;
        let span = st.width * 0.8;
        let x = -span / 2.0 + (k as f32 + 0.5) * span / n.max(1) as f32;
        match kind {
            FixtureKind::Par => (x, st.depth - 0.4, st.truss_back, true, 20.0),
            FixtureKind::Blinder => (x, st.depth - 0.3, 0.4, false, 75.0),
            FixtureKind::Strobe => (x * 0.3, st.depth - 0.5, st.truss_back, true, 30.0),
            FixtureKind::LedBar => (x, st.depth - 0.2, 0.1, false, 80.0),
            k if k.is_moving() => (x, 1.0, 0.3, false, 0.0),
            _ => (x, 0.4, st.truss_front, true, -35.0),
        }
    }

    /// Put a model into the project (a different version of one already there
    /// replaces it for every light using it) and optionally give it to `retarget`.
    /// The channels set by hand (scenes and "Canali" panel) follow the channels
    /// of the new model.
    pub fn install_def(&mut self, def: &FixtureDef, retarget: &[u32]) {
        let changed = self.project.custom_defs.iter().any(|d| d.id == def.id && d != def);
        let old: Vec<(u32, FixtureDef)> = self
            .project
            .fixtures
            .iter()
            .filter(|f| retarget.contains(&f.id) || (changed && f.def_id == def.id))
            .filter_map(|f| Some((f.id, self.project.def(&self.catalog, &f.def_id)?.clone())))
            .collect();
        if !self.catalog.iter().any(|d| d.id == def.id) {
            match self.project.custom_defs.iter_mut().find(|d| d.id == def.id) {
                Some(x) => *x = def.clone(),
                None => self.project.custom_defs.push(def.clone()),
            }
        }
        for f in self.project.fixtures.iter_mut().filter(|f| retarget.contains(&f.id)) {
            f.def_id = def.id.clone();
        }
        self.project.remap_fixture_channels(&old, def);
        let values = std::mem::take(&mut self.manual.values);
        for ((id, ch), v) in values {
            let to = match old.iter().find(|o| o.0 == id) {
                Some((_, od)) => channel_map(od, def).get(ch).copied().flatten(),
                None => Some(ch),
            };
            if let Some(ch) = to {
                self.manual.values.insert((id, ch), v);
            }
        }
    }

    pub fn add_fixtures(&mut self, def: FixtureDef, count: u32) {
        self.install_def(&def, &[]);
        let n = count.max(1) as usize;
        let mut addr = self.project.next_address(&self.catalog);
        let existing = self.project.fixtures.iter().filter(|f| f.def_id == def.id).count();
        self.sel_set.clear();
        for k in 0..n {
            let (x, y, z, hanging, aim) = self.place_new(def.kind, k, n);
            let id = self.project.next_id;
            self.project.next_id += 1;
            let group = self.project.ensure_group(auto_group(def.kind, y, self.project.stage.depth));
            let short = def.kind.label().split_whitespace().next().unwrap_or(ts("Faro")).to_string();
            self.project.fixtures.push(FixtureInstance {
                id,
                def_id: def.id.clone(),
                name: format!("{} {}", short, existing + k + 1),
                address: addr.min(512),
                x,
                y,
                z,
                hanging,
                group,
                aim_pan: 0.0,
                aim_tilt: aim,
                ..Default::default()
            });
            self.sel_set.insert(id);
            self.sel_fixture = Some(id);
            addr = addr.saturating_add(def.footprint());
        }
        self.status = crate::i18n::t(&format!("Aggiunti {n} × {}", def.name));
    }

    /// Give fixtures another model (e.g. the complete one just imported).
    fn replace_model(&mut self, ids: &[u32], def: FixtureDef) {
        self.install_def(&def, ids);
        let mut msg = t(&format!("{} fari ora sono «{}»", ids.len(), def.name));
        if !self.conflicts().is_empty() {
            msg.push_str(ts(" — attenzione: alcuni indirizzi DMX ora si sovrappongono (usa «Indirizzi in sequenza» o «Ripatch automatico»)"));
        }
        self.status = msg;
    }

    fn conflicts(&self) -> Vec<String> {
        let mut out = vec![];
        let ranges: Vec<(u32, u16, u16, String)> = self
            .project
            .fixtures
            .iter()
            .map(|f| {
                let n = self.project.def(&self.catalog, &f.def_id).map(|d| d.footprint()).unwrap_or(1);
                (f.id, f.address, f.address + n - 1, f.name.clone())
            })
            .collect();
        for (i, a) in ranges.iter().enumerate() {
            if a.2 > 512 || a.1 == 0 {
                out.push(crate::i18n::t(&format!("{} esce dall'universo DMX (1-512)", a.3)));
            }
            for b in ranges.iter().skip(i + 1) {
                if a.1 <= b.2 && b.1 <= a.2 {
                    out.push(crate::i18n::t(&format!("{} e {} si sovrappongono", a.3, b.3)));
                }
            }
        }
        out
    }

    pub fn ui_rig(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("catalog").default_width(340.0).min_width(260.0).max_width(520.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().id_salt("cat_outer").show(ui, |ui| self.catalog_panel(ui));
        });

        self.fixture_panel(ctx);
        self.def_editor(ctx);
        self.faders_panel(ctx);
        self.positions_panel(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.stage_mode, StageMode::Patch, ts("🔢 Patch DMX"));
                ui.selectable_value(&mut self.stage_mode, StageMode::Plan, ts("🗺 Palco 2D"));
                ui.selectable_value(&mut self.stage_mode, StageMode::Perspective, ts("🎭 Palco 2.5D"));
                ui.separator();
                ui.toggle_value(&mut self.show_faders, ts("🎚 Canali")).on_hover_text(ts("Fader dei canali DMX dei fari selezionati, sotto il palco"));
                if ui.toggle_value(&mut self.show_positions, ts("🎯 Posizioni")).on_hover_text(ts("Posizioni delle teste mobili valide per tutto lo show (es. «Cantante»): si puntano con un clic sul palco 2.5D")).clicked() && self.show_positions {
                    self.stage_mode = StageMode::Perspective;
                }
                ui.separator();
                let st = &mut self.project.stage;
                ui.label(ts("Palco"));
                ui.add(egui::DragValue::new(&mut st.width).range(3.0..=40.0).speed(0.1).suffix(ts(" m largo")));
                ui.add(egui::DragValue::new(&mut st.depth).range(2.0..=25.0).speed(0.1).suffix(ts(" m profondo")));
                ui.label(ts("Americane"));
                ui.add(egui::DragValue::new(&mut st.truss_front).range(1.0..=12.0).speed(0.05).suffix(ts(" m fronte")));
                ui.add(egui::DragValue::new(&mut st.truss_back).range(1.0..=12.0).speed(0.05).suffix(ts(" m fondo")));
            });
            let avail = ui.available_size();
            let t = self.now();
            match self.stage_mode {
                StageMode::Plan => {
                    let before: Vec<(u32, f32)> = self.project.fixtures.iter().map(|f| (f.id, f.y)).collect();
                    let mut sel = self.sel_fixture;
                    let mut set = std::mem::take(&mut self.sel_set);
                    let mut drag = self.plan_drag.take();
                    let marks = self.plan_marks();
                    let moved = stage::draw_plan(ui, vec2(avail.x, avail.y - 24.0), &mut self.project, &self.catalog, &self.states, &mut sel, &mut set, &mut drag, &marks);
                    self.sel_fixture = sel;
                    self.sel_set = set;
                    self.plan_drag = drag;
                    if moved {
                        self.sync_groups(&before);
                    }
                }
                StageMode::Patch => {
                    let uni = self.shared.lock().map(|s| s.universe).unwrap_or([0; 512]);
                    let mut sel = self.sel_fixture;
                    let mut set = std::mem::take(&mut self.sel_set);
                    let mut drag = self.patch_drag.take();
                    if crate::ui::patch::draw_patch(ui, vec2(avail.x, avail.y - 24.0), &mut self.project, &self.catalog, &uni, &mut sel, &mut set, &mut drag) {
                        self.status = ts("Indirizzi DMX aggiornati").into();
                    }
                    self.sel_fixture = sel;
                    self.sel_set = set;
                    self.patch_drag = drag;
                }
                StageMode::Perspective if self.project.settings.rack_mode() => {
                    ui.allocate_ui(vec2(avail.x, avail.y - 24.0), |ui| {
                        ui.set_min_size(vec2(avail.x, avail.y - 24.0));
                        ui.centered_and_justified(|ui| {
                            ui.label(RichText::new(ts("Modalità rack: anteprima 3D non disegnata su questo computer (si toglie nella scheda Live). Le luci in uscita non cambiano.")).color(Color32::GRAY));
                        });
                    });
                }
                StageMode::Perspective => {
                    // with a position open, a click on the stage aims the heads there
                    let editing = self.show_positions && self.pos_sel.and_then(|id| self.project.position(id)).is_some();
                    let pick = editing.then(|| self.click_height());
                    let marks = if editing { self.position_marks() } else { vec![] };
                    match stage::draw_perspective(ui, vec2(avail.x, avail.y - 24.0), &self.project, &self.catalog, &self.states, self.sel_fixture, t, pick, &marks, &mut self.gobos) {
                        Some(stage::StageClick::Fixture(id)) => {
                            let add = ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift);
                            self.select_fixture(id, add);
                        }
                        Some(stage::StageClick::Point(p)) => self.aim_position_at(p),
                        None => {}
                    }
                }
            }
            let hint = match self.stage_mode {
                StageMode::Patch => crate::ui::patch::summary(&self.project, &self.catalog, &self.patch_drag),
                StageMode::Perspective if self.show_positions => {
                    ts("Clic su un faro: selezionalo (Ctrl/Maiusc: aggiungi) · clic sul pavimento o sul fondale: le teste selezionate della posizione puntano lì (se nessuna è selezionata, tutte).").to_string()
                }
                _ => ts("Palco visto dall'alto (in basso il pubblico). Ctrl/Maiusc+clic: aggiungi alla selezione · trascina sul vuoto: selezione a riquadro · trascina un faro: sposta tutti i selezionati.").to_string(),
            };
            ui.label(RichText::new(hint).size(11.0).color(Color32::GRAY));
        });
    }

    /// Keep automatic groups in sync with the position (front/back) after moving:
    /// only lights still in the default group of their old place change group.
    fn sync_groups(&mut self, before: &[(u32, f32)]) {
        let depth = self.project.stage.depth;
        let cat = self.catalog.clone();
        for i in 0..self.project.fixtures.len() {
            let f = &self.project.fixtures[i];
            let Some(kind) = self.project.def(&cat, &f.def_id).map(|d| d.kind) else { continue };
            let Some((_, oy)) = before.iter().find(|b| b.0 == f.id) else { continue };
            let (was, now) = (auto_group(kind, *oy, depth), auto_group(kind, f.y, depth));
            let default_of = |p: &Project, k: GroupKind| p.group(k.idx() as u32).filter(|g| g.kind == k && g.name.is_empty()).map(|g| g.id);
            if was != now && Some(f.group) == default_of(&self.project, was) {
                let g = self.project.ensure_group(now);
                self.project.fixtures[i].group = g;
            }
        }
    }

    fn fixture_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("fixtures").default_width(340.0).resizable(true).show(ctx, |ui| {
            ui.heading(crate::i18n::t(&format!("Fari sul palco ({})", self.project.fixtures.len())));
            ui.horizontal(|ui| {
                if ui.button(ts("Ripatch automatico")).on_hover_text(ts("Riassegna gli indirizzi DMX in sequenza, senza sovrapposizioni")).clicked() {
                    let mut a = 1u16;
                    let cat = self.catalog.clone();
                    let sizes: Vec<u16> = self.project.fixtures.iter().map(|f| self.project.def(&cat, &f.def_id).map(|d| d.footprint()).unwrap_or(1)).collect();
                    for (f, n) in self.project.fixtures.iter_mut().zip(sizes) {
                        f.address = a.min(512);
                        a = a.saturating_add(n);
                    }
                    self.status = ts("Indirizzi DMX riassegnati").into();
                }
                if ui.button(ts("Tutti")).on_hover_text(ts("Seleziona tutti i fari")).clicked() {
                    self.sel_set = self.project.fixtures.iter().map(|f| f.id).collect();
                    self.sel_fixture = self.sel_set.iter().next().copied();
                }
                let used = self.project.next_address(&self.catalog) - 1;
                ui.label(RichText::new(crate::i18n::t(&format!("canali: {used}/512"))).color(Color32::GRAY));
            });
            // Inside its own child Ui: the number of warnings changes while typing an
            // address, and must not shift the auto ids of the widgets below (it would
            // make the address field lose focus after the first digit).
            let conflicts = self.conflicts();
            ui.vertical(|ui| {
                for c in conflicts.iter().take(4) {
                    ui.label(RichText::new(format!("⚠ {c}")).color(Color32::from_rgb(255, 150, 80)));
                }
            });
            ui.separator();
            let order = self.list_order();
            let mut clicked: Option<(u32, bool, bool)> = None;
            egui::ScrollArea::vertical().max_height(ui.available_height() * 0.4).id_salt("fx_list").show(ui, |ui| {
                for g in &self.project.groups {
                    let members: Vec<(u32, String, u16, u16)> = self
                        .project
                        .fixtures
                        .iter()
                        .filter(|f| f.group == g.id)
                        .map(|f| {
                            let n = self.project.def(&self.catalog, &f.def_id).map(|d| d.footprint()).unwrap_or(1);
                            (f.id, f.name.clone(), f.address, f.address + n - 1)
                        })
                        .collect();
                    if members.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(g.label()).strong().color(Color32::from_rgb(255, 200, 100)));
                    for (id, name, a, b) in members {
                        let txt = crate::i18n::t(&format!("{name}   DMX {a}-{b}"));
                        if ui.selectable_label(self.sel_set.contains(&id), txt).clicked() {
                            let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
                            clicked = Some((id, ctrl, shift));
                        }
                    }
                }
            });
            if let Some((id, ctrl, shift)) = clicked {
                if shift {
                    // range from the main selection to this one, in list order
                    let a = self.sel_fixture.and_then(|s| order.iter().position(|x| *x == s)).unwrap_or(0);
                    let b = order.iter().position(|x| *x == id).unwrap_or(0);
                    let (lo, hi) = (a.min(b), a.max(b));
                    if !ctrl {
                        self.sel_set.clear();
                    }
                    for x in &order[lo..=hi] {
                        self.sel_set.insert(*x);
                    }
                    self.sel_fixture = Some(id);
                } else {
                    self.select_fixture(id, ctrl);
                }
            }
            ui.label(RichText::new(ts("Ctrl+clic: aggiungi/togli · Maiusc+clic: intervallo")).size(10.5).color(Color32::GRAY));
            egui::CollapsingHeader::new(RichText::new(t(&format!("👥 Gruppi ({})", self.project.groups.len()))).strong())
                .id_salt("groups_editor")
                .show(ui, |ui| self.groups_editor(ui));
            ui.separator();
            // drop ids that no longer exist
            let ids: std::collections::BTreeSet<u32> = self.project.fixtures.iter().map(|f| f.id).collect();
            self.sel_set.retain(|x| ids.contains(x));
            if let Some(p) = self.sel_fixture {
                if !self.sel_set.contains(&p) {
                    self.sel_fixture = self.sel_set.iter().next().copied();
                }
            }
            egui::ScrollArea::vertical().id_salt("fx_props_scroll").show(ui, |ui| {
                if self.sel_set.len() > 1 {
                    self.multi_props(ui);
                } else {
                    self.single_props(ui);
                }
            });
        });
    }

    /// Every frame: lights put in a group that no scene lights make it automatic
    /// (see `Project::settle_scene_modes`), and the user is told.
    pub fn settle_scene_modes(&mut self) {
        let auto = self.project.settle_scene_modes();
        if auto.is_empty() {
            return;
        }
        let names: Vec<String> = auto.iter().filter_map(|id| self.project.group(*id)).map(|g| format!("«{}»", g.label())).collect();
        self.status = t(&format!(
            "Nessuna scena accendeva {}: ora segue le scene in automatico (si cambia in Fari e palco › Gruppi › Nelle scene).",
            names.join(", ")
        ));
    }

    /// Create, rename and delete the groups the show is programmed on.
    fn groups_editor(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(ts("Ogni scena dà colori, effetti e movimenti a ogni gruppo. Il tipo dice ai generatori automatici e ai colpi come usarlo: più gruppi possono avere lo stesso tipo (es. «Wash dietro» e «Spot dietro»)."))
                .size(10.5)
                .color(Color32::GRAY),
        );
        ui.label(
            RichText::new(ts("«Nelle scene»: un gruppo automatico prende in ogni scena la luce dagli altri gruppi (la luce frontale, gli stessi colori o colori abbinati), così i fari aggiunti in un locale funzionano con lo show già programmato."))
                .size(10.5)
                .color(Color32::GRAY),
        );
        let counts: Vec<usize> = self.project.groups.iter().map(|g| self.project.fixtures.iter().filter(|f| f.group == g.id).count()).collect();
        let mut remove = None;
        let mut select = None;
        let mut set_mode = None;
        egui::Grid::new("groups_grid").num_columns(5).spacing([6.0, 4.0]).show(ui, |ui| {
            for (g, n) in self.project.groups.iter_mut().zip(&counts) {
                ui.add(egui::TextEdit::singleline(&mut g.name).hint_text(g.kind.label()).desired_width(130.0));
                egui::ComboBox::from_id_salt(("gkind", g.id))
                    .width(130.0)
                    .selected_text(g.kind.label())
                    .show_ui(ui, |ui| {
                        for k in GroupKind::ALL {
                            ui.selectable_value(&mut g.kind, k, k.label());
                        }
                    })
                    .response
                    .on_hover_text(ts("Tipo del gruppo: come lo usano i generatori automatici e i colpi"));
                let cur = g.scenes;
                egui::ComboBox::from_id_salt(("gscenes", g.id))
                    .width(170.0)
                    .selected_text(cur.label())
                    .show_ui(ui, |ui| {
                        for m in SceneMode::CHOICES {
                            let on = cur == m || (cur == SceneMode::Unset && m == SceneMode::Programmed);
                            if ui.selectable_label(on, m.label()).clicked() && !on {
                                set_mode = Some((g.id, m));
                            }
                        }
                    })
                    .response
                    .on_hover_text(ts("Nelle scene: programmato scena per scena, o automatico (segue l'intensità e i colori degli altri gruppi in ogni scena, anche quando li cambi)"));
                if ui.small_button(t(&format!("{} fari", n))).on_hover_text(ts("Seleziona i fari del gruppo")).clicked() {
                    select = Some(g.id);
                }
                if ui.add_enabled(*n == 0, egui::Button::new("🗑").small()).on_hover_text(ts("Elimina il gruppo (solo se è vuoto)")).clicked() {
                    remove = Some(g.id);
                }
                ui.end_row();
            }
        });
        let mut add: Option<bool> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(ts("➕ Nuovo gruppo")).clicked() {
                add = Some(false);
            }
            if ui.add_enabled(!self.sel_set.is_empty(), egui::Button::new(ts("➕ Nuovo gruppo con i selezionati"))).clicked() {
                add = Some(true);
            }
        });
        if let Some(with_sel) = add {
            // same kind as the group most of the selected lights are in
            let mut kinds: Vec<(GroupKind, usize)> = vec![];
            for f in self.project.fixtures.iter().filter(|f| with_sel && self.sel_set.contains(&f.id)) {
                let k = self.project.group_kind(f.group);
                match kinds.iter_mut().find(|x| x.0 == k) {
                    Some(x) => x.1 += 1,
                    None => kinds.push((k, 1)),
                }
            }
            let kind = kinds.iter().max_by_key(|x| x.1).map(|x| x.0).unwrap_or(GroupKind::Extra);
            let n = self.project.groups.len() + 1 - GroupKind::ALL.len().min(self.project.groups.len());
            let id = self.project.add_group(t(&format!("Nuovo gruppo {}", n)), kind);
            if with_sel {
                for f in self.project.fixtures.iter_mut().filter(|f| self.sel_set.contains(&f.id)) {
                    f.group = id;
                }
            }
            self.status = ts("Gruppo creato: dagli un nome e scegli il tipo. Nelle scene ha i suoi colori, effetti e movimenti.").into();
        }
        if let Some((id, mode)) = set_mode {
            self.push_undo();
            if mode == SceneMode::Programmed {
                // from automatic: the scenes start from the light it had
                crate::follow::bake(&mut self.project, &self.catalog, id);
                self.status = ts("Gruppo programmato: nelle scene ha la luce che aveva in automatico, da cambiare scena per scena.").into();
            } else if let Some(g) = self.project.groups.iter_mut().find(|g| g.id == id) {
                g.scenes = mode;
            }
        }
        if let Some(id) = remove {
            self.project.remove_group(id);
        }
        if let Some(id) = select {
            self.sel_set = self.project.fixtures.iter().filter(|f| f.group == id).map(|f| f.id).collect();
            self.sel_fixture = self.sel_set.iter().next().copied();
        }
    }

    fn single_props(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.sel_fixture else {
            ui.label(ts("Seleziona un faro nella lista o sul palco."));
            return;
        };
        let defs = self.all_defs();
        let groups: Vec<(u32, String)> = self.project.groups.iter().map(|g| (g.id, g.label())).collect();
        let picked = self.picked_def();
        let Some(idx) = self.project.fixtures.iter().position(|f| f.id == id) else { return };
        let mut delete = false;
        let mut duplicate = false;
        let mut identify = false;
        let mut show_info = None;
        let mut open_lab = false;
        let mut new_model: Option<FixtureDef> = None;
        {
            let f = &mut self.project.fixtures[idx];
            let def = defs.iter().find(|d| d.id == f.def_id);
            egui::Grid::new("fx_props").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(ts("Nome"));
                ui.text_edit_singleline(&mut f.name);
                ui.end_row();
                ui.label(ts("Modello"));
                egui::ComboBox::from_id_salt("fx_model").width(200.0).selected_text(def.map(|d| d.name.clone()).unwrap_or_else(|| "?".into())).show_ui(ui, |ui| {
                    for d in &defs {
                        if ui.selectable_label(d.id == f.def_id, &d.name).clicked() && d.id != f.def_id {
                            new_model = Some(d.clone());
                        }
                    }
                });
                ui.end_row();
                ui.label(ts("Gruppo"));
                let cur = groups.iter().find(|g| g.0 == f.group).map(|g| g.1.clone()).unwrap_or_else(|| "?".into());
                egui::ComboBox::from_id_salt("fx_group").width(200.0).selected_text(cur).show_ui(ui, |ui| {
                    for (gid, name) in &groups {
                        ui.selectable_value(&mut f.group, *gid, name);
                    }
                });
                ui.end_row();
                ui.label(ts("Indirizzo DMX"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut f.address).range(1..=512));
                    if let Some(d) = def {
                        ui.label(crate::i18n::t(&format!("→ {} ({} canali)", f.address + d.footprint() - 1, d.footprint())));
                    }
                });
                ui.end_row();
                ui.label(ts("Posizione"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut f.x).speed(0.05).range(-20.0..=20.0).prefix(ts("x ")).suffix(ts(" m")));
                    ui.add(egui::DragValue::new(&mut f.y).speed(0.05).range(-2.0..=25.0).prefix(ts("prof. ")).suffix(ts(" m")));
                });
                ui.end_row();
                ui.label(ts("Altezza"));
                ui.add(egui::DragValue::new(&mut f.z).speed(0.05).range(0.0..=12.0).suffix(ts(" m")));
                ui.end_row();
                ui.label(ts("Montaggio"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f.hanging, false, ts("a terra"));
                    ui.radio_value(&mut f.hanging, true, ts("appeso"));
                });
                ui.end_row();
                let moving = def.map(|d| d.kind.is_moving()).unwrap_or(false);
                ui.label(if moving { ts("Pan di riposo") } else { ts("Rotazione") });
                ui.add(egui::Slider::new(&mut f.aim_pan, -180.0..=180.0).suffix("°"));
                ui.end_row();
                if moving {
                    ui.label(ts("Centro del pan"));
                    pan_home_combo(ui, "fx_home", &mut f.pan_home, false);
                    ui.end_row();
                    ui.label(ts("Inverti"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut f.pan_invert, ts("pan")).on_hover_text(ts(HOME_HINT));
                        ui.checkbox(&mut f.tilt_invert, ts("tilt")).on_hover_text(ts(HOME_HINT));
                    });
                    ui.end_row();
                }
                if !moving {
                    ui.label(ts("Inclinazione"));
                    ui.add(egui::Slider::new(&mut f.aim_tilt, -90.0..=90.0).suffix("°"))
                        .on_hover_text(ts("0° = dritto in verticale; positivo = verso il pubblico; negativo = verso il fondo"));
                    ui.end_row();
                }
            });
            if let Some(d) = def {
                ui.label(RichText::new(format!("{} — {}", d.kind.label(), d.capabilities())).size(11.0).color(Color32::GRAY));
            }
            ui.horizontal(|ui| {
                if ui.button(ts("💡 Identifica")).on_hover_text(ts("Accende solo questo faro per 3 secondi (anche sull'uscita DMX)")).clicked() {
                    identify = true;
                }
                if ui.add_enabled(def.is_some(), egui::Button::new(ts("ℹ Scheda"))).on_hover_text(ts("Dati del faro: dimensioni, peso, potenza, canali, ruote, link")).clicked() {
                    show_info = def.cloned();
                }
                let from_lib = def.is_some_and(|d| crate::ofl::path_of_id(&d.id).is_some_and(|p| p.is_file()));
                if ui
                    .add_enabled(from_lib, egui::Button::new(ts("🧪 Laboratorio")))
                    .on_hover_text(ts("Mappa un faro che non c'è in libreria partendo da questo modello: provi i canali uno alla volta, segni colori e gobo ed esporti un nuovo file OFL"))
                    .on_disabled_hover_text(ts("Solo per i modelli della libreria OFL o della libreria locale"))
                    .clicked()
                {
                    open_lab = true;
                }
                if ui.button(ts("⧉ Duplica")).clicked() {
                    duplicate = true;
                }
                if ui.button(ts("🗑 Elimina")).clicked() {
                    delete = true;
                }
            });
            if replace_button(ui, picked.as_ref(), def) {
                new_model = picked.clone();
            }
        }
        if self.project.def(&self.catalog, &self.project.fixtures[idx].def_id).is_some_and(|d| d.kind.is_moving()) {
            self.calib_ui(ui, vec![id]);
        }
        if let Some(d) = new_model {
            self.replace_model(&[id], d);
        }
        if show_info.is_some() {
            self.info_def = show_info;
        }
        if open_lab {
            self.open_lab(id);
        }
        if identify {
            if let Ok(mut s) = self.shared.lock() {
                s.identify = Some((vec![id], Instant::now()));
            }
        }
        if duplicate {
            self.duplicate_selected();
        }
        if delete {
            self.project.remove_fixtures(&[id].into_iter().collect());
            self.sel_fixture = None;
            self.sel_set.clear();
        }
    }

    fn duplicate_selected(&mut self) {
        let sel: Vec<FixtureInstance> = self.project.fixtures.iter().filter(|f| self.sel_set.contains(&f.id)).cloned().collect();
        let mut new_ids = std::collections::BTreeSet::new();
        for mut nf in sel {
            nf.id = self.project.next_id;
            self.project.next_id += 1;
            nf.x += 1.0;
            nf.address = self.project.next_address(&self.catalog);
            nf.name = crate::i18n::t(&format!("{} bis", nf.name));
            new_ids.insert(nf.id);
            self.project.fixtures.push(nf);
        }
        self.sel_fixture = new_ids.iter().next().copied();
        self.sel_set = new_ids;
    }

    /// Properties shared by several selected fixtures: a change applies to all.
    fn multi_props(&mut self, ui: &mut egui::Ui) {
        let ids = self.sel_set.clone();
        let n = ids.len();
        ui.label(RichText::new(crate::i18n::t(&format!("{n} fari selezionati"))).strong().size(15.0));
        ui.label(RichText::new(ts("Ogni modifica qui sotto vale per tutti i fari selezionati.")).size(11.0).color(Color32::GRAY));
        let picked = self.picked_def();
        let first = self.project.fixtures.iter().find(|f| Some(f.id) == self.sel_fixture || ids.contains(&f.id)).cloned();
        let Some(first) = first else { return };
        let sel: Vec<&FixtureInstance> = self.project.fixtures.iter().filter(|f| ids.contains(&f.id)).collect();
        let same_group = sel.iter().all(|f| f.group == first.group);
        let same_model = sel.iter().all(|f| f.def_id == first.def_id);
        let model = if same_model { self.project.def(&self.catalog, &first.def_id).cloned() } else { None };
        let groups: Vec<(u32, String)> = self.project.groups.iter().map(|g| (g.id, g.label())).collect();
        let mut group = first.group;
        let mut z = first.z;
        let mut hanging = first.hanging;
        let mut aim_pan = first.aim_pan;
        let mut aim_tilt = first.aim_tilt;
        let mut y = first.y;
        let moving: Vec<u32> = sel.iter().filter(|f| self.project.def(&self.catalog, &f.def_id).is_some_and(|d| d.kind.is_moving())).map(|f| f.id).collect();
        let heads: Vec<&FixtureInstance> = sel.iter().copied().filter(|f| moving.contains(&f.id)).collect();
        let mut pan_home = heads.first().map(|f| f.pan_home).unwrap_or_default();
        let home_mixed = heads.iter().any(|f| f.pan_home != pan_home);
        let mut pan_invert = heads.first().is_some_and(|f| f.pan_invert);
        let mut tilt_invert = heads.first().is_some_and(|f| f.tilt_invert);
        let (mut ch_home, mut ch_pinv, mut ch_tinv) = (false, false, false);
        let (mut ch_group, mut ch_z, mut ch_hang, mut ch_pan, mut ch_tilt, mut ch_y) = (false, false, false, false, false, false);
        egui::Grid::new("multi_props").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(ts("Modello"));
            ui.label(match &model {
                Some(d) => d.name.clone(),
                None => ts("(misto)").to_string(),
            });
            ui.end_row();
            ui.label(ts("Gruppo"));
            let cur = groups.iter().find(|g| g.0 == group).map(|g| g.1.clone()).unwrap_or_default();
            egui::ComboBox::from_id_salt("multi_group")
                .width(200.0)
                .selected_text(if same_group { cur } else { ts("(misto)").to_string() })
                .show_ui(ui, |ui| {
                    for (gid, name) in &groups {
                        if ui.selectable_value(&mut group, *gid, name).clicked() {
                            ch_group = true;
                        }
                    }
                });
            ui.end_row();
            ui.label(ts("Profondità"));
            ch_y = ui.add(egui::DragValue::new(&mut y).speed(0.05).range(-2.0..=25.0).suffix(ts(" m"))).changed();
            ui.end_row();
            ui.label(ts("Altezza"));
            ch_z = ui.add(egui::DragValue::new(&mut z).speed(0.05).range(0.0..=12.0).suffix(ts(" m"))).changed();
            ui.end_row();
            ui.label(ts("Montaggio"));
            ui.horizontal(|ui| {
                ch_hang |= ui.radio_value(&mut hanging, false, ts("a terra")).changed();
                ch_hang |= ui.radio_value(&mut hanging, true, ts("appeso")).changed();
            });
            ui.end_row();
            ui.label(ts("Pan / rotazione"));
            ch_pan = ui.add(egui::Slider::new(&mut aim_pan, -180.0..=180.0).suffix("°")).changed();
            ui.end_row();
            ui.label(ts("Inclinazione"));
            ch_tilt = ui.add(egui::Slider::new(&mut aim_tilt, -90.0..=90.0).suffix("°")).changed();
            ui.end_row();
            if !moving.is_empty() {
                ui.label(ts("Centro del pan"));
                ch_home = pan_home_combo(ui, "multi_home", &mut pan_home, home_mixed);
                ui.end_row();
                ui.label(ts("Inverti"));
                ui.horizontal(|ui| {
                    ch_pinv = ui.checkbox(&mut pan_invert, ts("pan")).on_hover_text(ts(HOME_HINT)).changed();
                    ch_tinv = ui.checkbox(&mut tilt_invert, ts("tilt")).on_hover_text(ts(HOME_HINT)).changed();
                });
                ui.end_row();
            }
        });
        if !moving.is_empty() {
            self.calib_ui(ui, moving.clone());
        }
        let mut identify = false;
        let mut dup = false;
        let mut del = false;
        let mut align_row = false;
        let mut spread = false;
        let mut mirror = false;
        let mut repatch = false;
        ui.horizontal_wrapped(|ui| {
            align_row = ui.button(ts("⇔ Allinea in riga")).on_hover_text(ts("Stessa profondità e altezza del faro principale")).clicked();
            spread = ui.button(ts("↔ Distribuisci")).on_hover_text(ts("Spaziatura uguale tra il più a sinistra e il più a destra")).clicked();
            mirror = ui.button(ts("⇋ Specchia")).on_hover_text(ts("Ribalta destra/sinistra rispetto al centro del palco")).clicked();
        });
        ui.horizontal_wrapped(|ui| {
            repatch = ui.button(ts("Indirizzi in sequenza")).on_hover_text(ts("Indirizzi DMX consecutivi a partire dal primo selezionato")).clicked();
            identify = ui.button(ts("💡 Identifica")).clicked();
            dup = ui.button(ts("⧉ Duplica")).clicked();
            del = ui.button(ts("🗑 Elimina")).clicked();
        });
        let replace = replace_button(ui, picked.as_ref(), model.as_ref());
        let cat = self.catalog.clone();
        let sizes: std::collections::HashMap<u32, u16> = self
            .project
            .fixtures
            .iter()
            .map(|f| (f.id, self.project.def(&cat, &f.def_id).map(|d| d.footprint()).unwrap_or(1)))
            .collect();
        let before: Vec<(u32, f32)> = self.project.fixtures.iter().map(|f| (f.id, f.y)).collect();
        let (mut minx, mut maxx) = (f32::MAX, f32::MIN);
        for f in self.project.fixtures.iter().filter(|f| ids.contains(&f.id)) {
            minx = minx.min(f.x);
            maxx = maxx.max(f.x);
        }
        let mut order: Vec<u32> = ids.iter().copied().collect();
        order.sort_by(|a, b| {
            let fx = |id: &u32| self.project.fixtures.iter().find(|f| f.id == *id).map(|f| f.x).unwrap_or(0.0);
            fx(a).total_cmp(&fx(b))
        });
        let mut addr = self.project.fixtures.iter().filter(|f| ids.contains(&f.id)).map(|f| f.address).min().unwrap_or(1);
        if repatch {
            let mut by_addr: Vec<(u16, u32)> = self.project.fixtures.iter().filter(|f| ids.contains(&f.id)).map(|f| (f.address, f.id)).collect();
            by_addr.sort();
            for (_, id) in by_addr {
                if let Some(f) = self.project.fixtures.iter_mut().find(|f| f.id == id) {
                    f.address = addr.min(512);
                    addr = addr.saturating_add(*sizes.get(&id).unwrap_or(&1));
                }
            }
        }
        for f in self.project.fixtures.iter_mut().filter(|f| ids.contains(&f.id)) {
            if ch_group {
                f.group = group;
            }
            if ch_z {
                f.z = z;
            }
            if ch_y {
                f.y = y;
            }
            if ch_hang {
                f.hanging = hanging;
            }
            if ch_pan {
                f.aim_pan = aim_pan;
            }
            if ch_tilt {
                f.aim_tilt = aim_tilt;
            }
            if moving.contains(&f.id) {
                if ch_home {
                    f.pan_home = pan_home;
                }
                if ch_pinv {
                    f.pan_invert = pan_invert;
                }
                if ch_tinv {
                    f.tilt_invert = tilt_invert;
                }
            }
            if align_row {
                f.y = first.y;
                f.z = first.z;
            }
            if mirror {
                f.x = -f.x;
                f.aim_pan = -f.aim_pan;
            }
            if spread && order.len() > 1 {
                let k = order.iter().position(|x| *x == f.id).unwrap_or(0) as f32;
                f.x = minx + (maxx - minx) * k / (order.len() - 1) as f32;
            }
        }
        if ch_y || align_row {
            self.sync_groups(&before);
        }
        if identify {
            if let Ok(mut s) = self.shared.lock() {
                s.identify = Some((ids.iter().copied().collect(), Instant::now()));
            }
        }
        if dup {
            self.duplicate_selected();
        }
        if del {
            self.project.remove_fixtures(&ids);
            self.sel_set.clear();
            self.sel_fixture = None;
        } else if let (true, Some(d)) = (replace, picked) {
            let list: Vec<u32> = ids.iter().copied().collect();
            self.replace_model(&list, d);
        }
    }
}
