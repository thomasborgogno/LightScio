//! "Fari e palco" tab: fixture catalog (generic, favourites, local library, Open Fixture Library),
//! custom fixtures, patch, placement and multi-selection editing.

use crate::app::*;
#[allow(unused_imports)]
use crate::i18n::{t, ts};
use crate::model::*;
use crate::stage;
use egui::{vec2, Color32, RichText};
use std::time::Instant;

const MAX_RESULTS: usize = 200;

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

impl App {
    fn all_defs(&self) -> Vec<FixtureDef> {
        let mut v = self.project.custom_defs.clone();
        for f in &self.favorites {
            if !v.iter().any(|d| d.id == f.id) {
                v.push(f.clone());
            }
        }
        v.extend(self.catalog.iter().cloned());
        v
    }

    /// The fixture model currently picked in the catalog (generic, favourite or library).
    fn picked_def(&mut self) -> Option<FixtureDef> {
        if let Some((path, mode)) = self.ofl_pick.clone() {
            let entry = self.ofl_cache.entry(path.clone()).or_insert_with(|| crate::ofl::load(&path));
            return entry.as_ref().ok().and_then(|v| v.get(mode).or(v.first()).cloned());
        }
        self.all_defs().into_iter().find(|d| d.id == self.catalog_pick)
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

    /// Models coming from favourites / the library are copied into the project
    /// (a newer version of a model already there replaces it).
    fn store_def(&mut self, def: &FixtureDef) {
        if !self.catalog.iter().any(|d| d.id == def.id) {
            if let Some(x) = self.project.custom_defs.iter_mut().find(|d| d.id == def.id) {
                *x = def.clone();
            } else {
                self.project.custom_defs.push(def.clone());
            }
        }
    }

    fn add_fixtures(&mut self, def: FixtureDef, count: u32) {
        self.store_def(&def);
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
            });
            self.sel_set.insert(id);
            self.sel_fixture = Some(id);
            addr = addr.saturating_add(def.footprint());
        }
        self.status = crate::i18n::t(&format!("Aggiunti {n} × {}", def.name));
    }

    /// Give fixtures another model (e.g. the complete one just imported): the
    /// channels set by hand (scenes and "Canali" panel) follow the new channels.
    fn replace_model(&mut self, ids: &[u32], def: FixtureDef) {
        // a newer version of a model in the project changes every light using it
        let changed_in_place = self.project.custom_defs.iter().any(|d| d.id == def.id && *d != def);
        let old: Vec<(u32, FixtureDef)> = self
            .project
            .fixtures
            .iter()
            .filter(|f| ids.contains(&f.id) || (changed_in_place && f.def_id == def.id))
            .filter_map(|f| Some((f.id, self.project.def(&self.catalog, &f.def_id)?.clone())))
            .collect();
        self.store_def(&def);
        for f in self.project.fixtures.iter_mut().filter(|f| ids.contains(&f.id)) {
            f.def_id = def.id.clone();
        }
        self.project.remap_fixture_channels(&old, &def);
        let values = std::mem::take(&mut self.manual.values);
        for ((id, ch), v) in values {
            let to = match old.iter().find(|o| o.0 == id) {
                Some((_, od)) => channel_map(od, &def).get(ch).copied().flatten(),
                None => Some(ch),
            };
            if let Some(ch) = to {
                self.manual.values.insert((id, ch), v);
            }
        }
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

    fn catalog_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading(ts("Catalogo fari"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(ts("🔍 Cerca marca o modello…")).desired_width(260.0));
            if !self.search.is_empty() && ui.small_button("×").clicked() {
                self.search.clear();
            }
        });
        let q = self.search.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let matches = |text: &str| {
            let t = text.to_lowercase();
            words.iter().all(|w| t.contains(w))
        };
        let mut pick_def: Option<String> = None;
        let mut pick_ofl: Option<std::path::PathBuf> = None;
        let mut import_local = false;
        egui::ScrollArea::vertical().max_height(ui.available_height() * 0.5).id_salt("cat_list").auto_shrink([false, false]).show(ui, |ui| {
            let fav_ids: Vec<String> = self.favorites.iter().map(|f| f.id.clone()).collect();
            let favs: Vec<&FixtureDef> = self.favorites.iter().filter(|d| matches(&d.name)).collect();
            if !favs.is_empty() {
                ui.label(RichText::new(ts("★ Preferiti")).strong().color(Color32::from_rgb(255, 210, 80)));
                for d in favs {
                    let sel = self.ofl_pick.is_none() && self.catalog_pick == d.id;
                    if ui.selectable_label(sel, crate::i18n::t(&format!("★ {} · {} can.", d.name, d.channels.len()))).clicked() {
                        pick_def = Some(d.id.clone());
                    }
                }
            }
            let mine: Vec<&FixtureDef> =
                self.project.custom_defs.iter().filter(|d| !fav_ids.contains(&d.id) && matches(&d.name)).collect();
            if !mine.is_empty() {
                ui.label(RichText::new(ts("Nel progetto")).strong().color(Color32::from_rgb(255, 200, 100)));
                for d in mine {
                    let sel = self.ofl_pick.is_none() && self.catalog_pick == d.id;
                    if ui.selectable_label(sel, crate::i18n::t(&format!("{} · {} can.", d.name, d.channels.len()))).clicked() {
                        pick_def = Some(d.id.clone());
                    }
                }
            }
            // fixtures imported by the user: always listed (few of them)
            ui.horizontal(|ui| {
                ui.label(RichText::new(ts("📁 Libreria locale")).strong().color(Color32::from_rgb(140, 210, 160)));
                if ui
                    .small_button(ts("📥 Importa…"))
                    .on_hover_text(ts("Importa fixture in formato Open Fixture Library (.json, anche quelle create con l'editor del sito): vengono copiate nella libreria locale del programma"))
                    .clicked()
                {
                    import_local = true;
                }
            });
            let local: Vec<&crate::ofl::OflEntry> = self.local_lib.iter().filter(|e| words.iter().all(|w| e.key.contains(w))).collect();
            if self.local_lib.is_empty() {
                ui.label(RichText::new(ts("Nessuna fixture importata.")).size(11.0).color(Color32::GRAY));
            }
            for e in local {
                let sel = self.ofl_pick.as_ref().map(|(p, _)| p == &e.path).unwrap_or(false);
                if ui.selectable_label(sel, format!("{} — {}  ({})", e.manufacturer, e.model, e.kind)).clicked() {
                    pick_ofl = Some(e.path.clone());
                }
            }
            for kind in FixtureKind::ALL {
                let items: Vec<&FixtureDef> =
                    self.catalog.iter().filter(|d| d.kind == kind && (matches(&d.name) || matches(kind.label()))).collect();
                if items.is_empty() {
                    continue;
                }
                ui.label(RichText::new(crate::i18n::t(&format!("Generici · {}", kind.label()))).strong().color(Color32::from_rgb(200, 170, 110)));
                for d in items {
                    let sel = self.ofl_pick.is_none() && self.catalog_pick == d.id;
                    if ui.selectable_label(sel, crate::i18n::t(&format!("{} · {} can.", d.name, d.channels.len()))).clicked() {
                        pick_def = Some(d.id.clone());
                    }
                }
            }
            ui.separator();
            if self.ofl.is_empty() {
                if let Some(b) = self.ofl_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(ts(b));
                    });
                } else {
                    ui.label(RichText::new(ts("Libreria fixture non ancora scaricata: vedi «Libreria fixture» qui sotto.")).color(Color32::GRAY));
                }
            } else if words.is_empty() {
                ui.label(RichText::new(crate::i18n::t(&format!("Libreria fixture: {} modelli. Scrivi nella ricerca per trovarli.", self.ofl.len()))).color(Color32::GRAY));
            } else {
                let found: Vec<&crate::ofl::OflEntry> = self.ofl.iter().filter(|e| words.iter().all(|w| e.key.contains(w))).collect();
                ui.label(RichText::new(crate::i18n::t(&format!("Libreria fixture · {} risultati", found.len()))).strong().color(Color32::from_rgb(120, 190, 255)));
                for e in found.iter().take(MAX_RESULTS) {
                    let sel = self.ofl_pick.as_ref().map(|(p, _)| p == &e.path).unwrap_or(false);
                    if ui.selectable_label(sel, format!("{} — {}  ({})", e.manufacturer, e.model, e.kind)).clicked() {
                        pick_ofl = Some(e.path.clone());
                    }
                }
                if found.len() > MAX_RESULTS {
                    ui.label(RichText::new(crate::i18n::t(&format!("…e altri {}: affina la ricerca", found.len() - MAX_RESULTS))).color(Color32::GRAY));
                }
            }
        });
        if let Some(id) = pick_def {
            self.catalog_pick = id;
            self.ofl_pick = None;
        }
        if let Some(p) = pick_ofl {
            self.ofl_pick = Some((p, 0));
        }
        if import_local {
            self.pick_local_import();
        }
        ui.separator();

        // details of the picked model
        if let Some((path, mode)) = self.ofl_pick.clone() {
            let res = self.ofl_cache.entry(path.clone()).or_insert_with(|| crate::ofl::load(&path)).clone();
            match res {
                Ok(modes) if modes.len() > 1 => {
                    let mut m = mode.min(modes.len() - 1);
                    egui::ComboBox::from_id_salt("ofl_mode")
                        .width(280.0)
                        .selected_text(crate::i18n::t(&format!("Modo: {} ({} can.)", modes[m].name.rsplit("— ").next().unwrap_or(""), modes[m].channels.len())))
                        .show_ui(ui, |ui| {
                            for (i, d) in modes.iter().enumerate() {
                                ui.selectable_value(&mut m, i, crate::i18n::t(&format!("{} ({} canali)", d.name.rsplit("— ").next().unwrap_or(""), d.channels.len())));
                            }
                        });
                    self.ofl_pick = Some((path, m));
                }
                Ok(_) => {}
                Err(e) => {
                    ui.label(RichText::new(crate::i18n::t(&format!("Impossibile leggere il file: {e}"))).color(Color32::from_rgb(255, 140, 80)));
                }
            }
        }
        if let Some(d) = self.picked_def() {
            ui.label(RichText::new(&d.name).strong());
            ui.label(RichText::new(format!("{} · {}", d.kind.label(), d.capabilities())).size(11.0));
            egui::ScrollArea::vertical().max_height(200.0).id_salt("ch_list").show(ui, |ui| crate::ui_fixture_info::channels_ui(ui, "cat_ch", &d));
            ui.horizontal(|ui| {
                ui.label(ts("Quanti"));
                ui.add(egui::DragValue::new(&mut self.add_count).range(1..=24));
                if ui.button(RichText::new(ts("➕ Aggiungi al palco")).strong()).clicked() {
                    self.add_fixtures(d.clone(), self.add_count);
                }
            });
            ui.horizontal(|ui| {
                let is_fav = self.favorites.iter().any(|f| f.id == d.id);
                let star = if is_fav { ts("★ Togli dai preferiti") } else { ts("☆ Aggiungi ai preferiti") };
                if ui.button(star).clicked() {
                    if is_fav {
                        self.favorites.retain(|f| f.id != d.id);
                    } else {
                        self.favorites.push(d.clone());
                    }
                }
                if ui.button(ts("ℹ Scheda")).on_hover_text(ts("Dati del faro: dimensioni, peso, potenza, canali, ruote, link")).clicked() {
                    self.info_def = Some(d.clone());
                }
                if ui.button(ts("✏ Duplica e modifica")).clicked() {
                    let mut nd = d.clone();
                    nd.custom = true;
                    nd.id = String::new();
                    nd.name = crate::i18n::t(&format!("{} (mio)", d.name));
                    self.edit_def = Some(nd);
                }
                if d.custom && self.project.custom_defs.iter().any(|x| x.id == d.id) {
                    let used = self.project.fixtures.iter().any(|f| f.def_id == d.id);
                    if ui.add_enabled(!used, egui::Button::new("🗑")).on_hover_text(ts("Togli il modello dal progetto (solo se non usato)")).clicked() {
                        self.project.custom_defs.retain(|x| x.id != d.id);
                    }
                }
            });
            let local = self.ofl_pick.as_ref().map(|p| p.0.clone()).filter(|p| crate::ofl::is_local(p));
            if let Some(path) = local {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ts("📁 Dalla libreria locale")).size(11.0).color(Color32::from_rgb(140, 210, 160)));
                    if ui
                        .small_button(ts("🗑 Togli dalla libreria locale"))
                        .on_hover_text(ts("Cancella la fixture importata. I fari già sul palco restano: il loro modello è salvato nel progetto."))
                        .clicked()
                    {
                        match crate::ofl::remove_local(&path) {
                            Ok(()) => {
                                self.ofl_cache.remove(&path);
                                self.ofl_pick = None;
                                self.local_lib = crate::ofl::local_dir().map(|d| crate::ofl::scan(&d)).unwrap_or_default();
                                self.status = t(&format!("«{}» tolta dalla libreria locale", d.name));
                            }
                            Err(e) => self.status = t(&format!("Impossibile togliere la fixture: {}", e)),
                        }
                    }
                });
            }
            if !self.sel_set.is_empty() {
                ui.label(RichText::new(ts("Per dare questo modello ai fari selezionati sul palco usa «🔁 Sostituisci modello» nel pannello a destra.")).size(10.5).color(Color32::GRAY));
            }
        }
        ui.separator();
        if ui.button(ts("✏ Nuovo faro personalizzato…")).clicked() {
            self.edit_def = Some(FixtureDef {
                id: String::new(),
                name: ts("Il mio faro").into(),
                kind: FixtureKind::Par,
                channels: vec![
                    ch(ts("Dimmer"), ChannelKind::Dimmer, 0),
                    ch(ts("Rosso"), ChannelKind::Red, 0),
                    ch(ts("Verde"), ChannelKind::Green, 0),
                    ch(ts("Blu"), ChannelKind::Blue, 0),
                ],
                pan_range: 540.0,
                tilt_range: 270.0,
                color_wheel: vec![],
                beam_angle: 25.0,
                shutter_open: 255,
                shutter_closed: 0,
                strobe_min: 10,
                strobe_max: 250,
                custom: true,
                wheels: vec![],
        info: None,
            });
        }
        let open_lib = self.ofl_info.is_none() && self.ofl_rx.is_none();
        egui::CollapsingHeader::new(ts("Libreria fixture")).id_salt("ofl_lib").default_open(open_lib).show(ui, |ui| self.ofl_panel(ui));
    }

    /// Version, download and update of the Open Fixture Library.
    fn ofl_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new(ts("Modelli dalla ")).size(11.0).color(Color32::GRAY));
            ui.hyperlink_to(RichText::new("Open Fixture Library").size(11.0), crate::ofl::SITE);
            ui.label(RichText::new(ts(", scaricati da Internet e aggiornati dall'app.")).size(11.0).color(Color32::GRAY));
        });
        match &self.ofl_info {
            Some(i) => {
                ui.label(RichText::new(crate::i18n::t(&format!("Versione del {} ({}) · {} modelli", i.day(), i.short(), self.ofl.len()))).size(11.5));
            }
            None => {
                ui.label(RichText::new(ts("Non ancora scaricata (circa 4 MB).")).size(11.5));
            }
        }
        if let Some(b) = self.ofl_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(ts(b)).size(11.0));
            });
            if b.starts_with("Scarico") {
                let p = self.ofl_progress.lock().map(|p| *p).unwrap_or(0.0);
                ui.add(egui::ProgressBar::new(p).desired_width(220.0).show_percentage());
            }
        } else if let Some(e) = &self.ofl_error {
            ui.label(RichText::new(crate::i18n::t(&format!("Aggiornamento non riuscito: {e}"))).size(11.0).color(Color32::from_rgb(255, 140, 80)));
        }
        ui.horizontal(|ui| {
            let busy = self.ofl_rx.is_some();
            let label = if self.ofl_info.is_none() { ts("⬇ Scarica libreria") } else { ts("⟳ Controlla aggiornamenti") };
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                self.start_ofl(crate::ofl::Update::Now, true);
            }
        });
        ui.checkbox(&mut self.prefs.ofl_auto, ts("Aggiorna automaticamente (controllo una volta al giorno)"));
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
                    let moved = stage::draw_plan(ui, vec2(avail.x, avail.y - 24.0), &mut self.project, &self.catalog, &self.states, &mut sel, &mut set, &mut drag);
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
                    if crate::patch::draw_patch(ui, vec2(avail.x, avail.y - 24.0), &mut self.project, &self.catalog, &uni, &mut sel, &mut set, &mut drag) {
                        self.status = ts("Indirizzi DMX aggiornati").into();
                    }
                    self.sel_fixture = sel;
                    self.sel_set = set;
                    self.patch_drag = drag;
                }
                StageMode::Perspective => {
                    // with a position open, a click on the stage aims the heads there
                    let editing = self.show_positions && self.pos_sel.and_then(|id| self.project.position(id)).is_some();
                    let pick = editing.then_some(self.pos_height);
                    let marks = if editing { self.position_marks() } else { vec![] };
                    match stage::draw_perspective(ui, vec2(avail.x, avail.y - 24.0), &self.project, &self.catalog, &self.states, self.sel_fixture, t, pick, &marks) {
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
                StageMode::Patch => crate::patch::summary(&self.project, &self.catalog, &self.patch_drag),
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

    /// Create, rename and delete the groups the show is programmed on.
    fn groups_editor(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(ts("Ogni scena dà colori, effetti e movimenti a ogni gruppo. Il tipo dice ai generatori automatici e ai colpi come usarlo: più gruppi possono avere lo stesso tipo (es. «Wash dietro» e «Spot dietro»)."))
                .size(10.5)
                .color(Color32::GRAY),
        );
        let counts: Vec<usize> = self.project.groups.iter().map(|g| self.project.fixtures.iter().filter(|f| f.group == g.id).count()).collect();
        let mut remove = None;
        let mut select = None;
        egui::Grid::new("groups_grid").num_columns(4).spacing([6.0, 4.0]).show(ui, |ui| {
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
        if let Some(d) = new_model {
            self.replace_model(&[id], d);
        }
        if show_info.is_some() {
            self.info_def = show_info;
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
            self.project.fixtures.remove(idx);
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
        });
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
            self.project.fixtures.retain(|f| !ids.contains(&f.id));
            self.sel_set.clear();
            self.sel_fixture = None;
        } else if let (true, Some(d)) = (replace, picked) {
            let list: Vec<u32> = ids.iter().copied().collect();
            self.replace_model(&list, d);
        }
    }

    fn def_editor(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.edit_def.take() else { return };
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        egui::Window::new(ts("Faro personalizzato")).open(&mut open).default_width(520.0).resizable(true).show(ctx, |ui| {
            egui::Grid::new("def_head").num_columns(2).show(ui, |ui| {
                ui.label(ts("Nome modello"));
                ui.text_edit_singleline(&mut d.name);
                ui.end_row();
                ui.label(ts("Tipo"));
                egui::ComboBox::from_id_salt("def_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                    for k in FixtureKind::ALL {
                        ui.selectable_value(&mut d.kind, k, k.label());
                    }
                });
                ui.end_row();
                ui.label(ts("Apertura fascio"));
                ui.add(egui::Slider::new(&mut d.beam_angle, 2.0..=70.0).suffix("°"));
                ui.end_row();
                if d.kind.is_moving() {
                    ui.label(ts("Escursione pan / tilt"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut d.pan_range).range(90.0..=720.0).suffix("°"));
                        ui.add(egui::DragValue::new(&mut d.tilt_range).range(90.0..=360.0).suffix("°"));
                    });
                    ui.end_row();
                }
                if d.has(ChannelKind::Shutter) || d.has(ChannelKind::Strobe) {
                    ui.label(ts("Shutter aperto / chiuso"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut d.shutter_open));
                        ui.add(egui::DragValue::new(&mut d.shutter_closed));
                    });
                    ui.end_row();
                    ui.label(ts("Strobo lento → veloce"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut d.strobe_min));
                        ui.add(egui::DragValue::new(&mut d.strobe_max));
                    });
                    ui.end_row();
                }
            });
            ui.separator();
            ui.label(RichText::new(ts("Canali DMX (nell'ordine del manuale del faro)")).strong());
            let mut remove = None;
            let mut swap = None;
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("def_ch").num_columns(5).striped(true).show(ui, |ui| {
                    let n = d.channels.len();
                    for (i, c) in d.channels.iter_mut().enumerate() {
                        ui.label(format!("{}", i + 1));
                        ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(130.0));
                        egui::ComboBox::from_id_salt(("chk", i)).width(150.0).selected_text(c.kind.label()).show_ui(ui, |ui| {
                            for k in ChannelKind::ALL {
                                ui.selectable_value(&mut c.kind, k, k.label());
                            }
                        });
                        ui.add(egui::DragValue::new(&mut c.default)).on_hover_text(ts("Valore di riposo / fisso"));
                        ui.horizontal(|ui| {
                            if i > 0 && ui.small_button("↑").clicked() {
                                swap = Some((i, i - 1));
                            }
                            if i + 1 < n && ui.small_button("↓").clicked() {
                                swap = Some((i, i + 1));
                            }
                            if ui.small_button("×").clicked() {
                                remove = Some(i);
                            }
                        });
                        ui.end_row();
                    }
                });
            });
            if let Some((a, b)) = swap {
                d.channels.swap(a, b);
            }
            if let Some(i) = remove {
                d.channels.remove(i);
            }
            if ui.button(ts("+ Aggiungi canale")).clicked() {
                d.channels.push(ch(&crate::i18n::t(&format!("Canale {}", d.channels.len() + 1)), ChannelKind::Other, 0));
            }
            if d.has(ChannelKind::ColorWheel) {
                ui.separator();
                ui.label(RichText::new(ts("Ruota colori: valore DMX → colore")).strong());
                let mut rm = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, s) in d.color_wheel.iter_mut().enumerate() {
                        ui.add(egui::DragValue::new(&mut s.value));
                        ui.color_edit_button_srgb(&mut s.color);
                        if ui.small_button("×").clicked() {
                            rm = Some(i);
                        }
                        ui.add_space(6.0);
                    }
                });
                if let Some(i) = rm {
                    d.color_wheel.remove(i);
                }
                if ui.button(ts("+ Colore")).clicked() {
                    let v = d.color_wheel.last().map(|s| s.value.saturating_add(10)).unwrap_or(0);
                    d.color_wheel.push(ColorSlot { value: v, color: [255, 255, 255] });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new(ts("💾 Salva modello")).strong()).clicked() {
                    save = true;
                }
                if ui.button(ts("Annulla")).clicked() {
                    cancel = true;
                }
            });
        });
        if save {
            d.custom = true;
            if d.id.is_empty() {
                d.id = format!("custom-{}-{}", self.project.custom_defs.len() + 1, d.name.len());
                while self.project.custom_defs.iter().any(|x| x.id == d.id) {
                    d.id.push('x');
                }
            }
            // channels set by hand in the scenes follow the edited channel list
            if let Some(old) = self.project.custom_defs.iter().find(|x| x.id == d.id).cloned() {
                let olds: Vec<(u32, FixtureDef)> = self.project.fixtures.iter().filter(|f| f.def_id == d.id).map(|f| (f.id, old.clone())).collect();
                self.project.remap_fixture_channels(&olds, &d);
            }
            if let Some(x) = self.project.custom_defs.iter_mut().find(|x| x.id == d.id) {
                *x = d.clone();
            } else {
                self.project.custom_defs.push(d.clone());
            }
            if let Some(f) = self.favorites.iter_mut().find(|x| x.id == d.id) {
                *f = d.clone();
            }
            self.catalog_pick = d.id.clone();
            self.ofl_pick = None;
            self.status = crate::i18n::t(&format!("Modello «{}» salvato nel progetto", d.name));
            return;
        }
        if open && !cancel {
            self.edit_def = Some(d);
        }
    }
}

impl App {
    /// Choose OFL fixture files to copy into the local library.
    pub fn pick_local_import(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter(ts("Fixture Open Fixture Library"), &["json"]).pick_files() else { return };
        let items: Vec<crate::ofl::ImportItem> = files.iter().flat_map(|p| crate::ofl::read_import(p)).collect();
        if !items.is_empty() {
            self.local_import = Some(items);
        }
    }

    /// Confirm the import: manufacturer of each fixture, what is not valid.
    pub fn ui_local_import(&mut self, ctx: &egui::Context) {
        let Some(mut items) = self.local_import.take() else { return };
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        egui::Window::new(ts("Importa fixture nella libreria locale")).open(&mut open).default_width(620.0).collapsible(false).show(ctx, |ui| {
            ui.label(ts("Le fixture vengono copiate nella libreria locale del programma e restano disponibili in tutti i progetti, nel catalogo sotto «📁 Libreria locale»."));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("local_import").num_columns(4).striped(true).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label(RichText::new(ts("Faro")).strong());
                    ui.label(RichText::new(ts("Marca")).strong());
                    ui.label(RichText::new(ts("Esito")).strong());
                    ui.end_row();
                    for it in items.iter_mut() {
                        ui.add_enabled(it.check.is_ok(), egui::Checkbox::without_text(&mut it.import));
                        ui.label(&it.name).on_hover_text(&it.source);
                        if it.check.is_ok() {
                            ui.add(egui::TextEdit::singleline(&mut it.manufacturer).hint_text(ts("marca")).desired_width(150.0));
                        } else {
                            ui.label("");
                        }
                        match &it.check {
                            Ok(n) => {
                                let again = crate::ofl::local_file(it).map(|p| p.is_file()).unwrap_or(false);
                                let mut txt = t(&format!("{} modi DMX", n));
                                if again {
                                    txt.push_str(ts(" · sostituisce quella già importata"));
                                }
                                ui.label(RichText::new(txt).color(Color32::from_rgb(120, 220, 140)));
                            }
                            Err(e) => {
                                ui.label(RichText::new(t(e)).color(Color32::from_rgb(255, 140, 80)));
                            }
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            let n = items.iter().filter(|x| x.import && x.check.is_ok()).count();
            ui.horizontal(|ui| {
                go = ui.add_enabled(n > 0, egui::Button::new(RichText::new(t(&format!("📥 Importa {} fixture", n))).strong())).clicked();
                cancel = ui.button(ts("Annulla")).clicked();
            });
        });
        if go {
            let mut done = 0;
            let mut errors = vec![];
            let mut last = None;
            for it in items.iter().filter(|x| x.import && x.check.is_ok()) {
                match crate::ofl::import_local(it) {
                    Ok(p) => {
                        self.ofl_cache.remove(&p);
                        last = Some(p);
                        done += 1;
                    }
                    Err(e) => errors.push(format!("{}: {}", it.name, e)),
                }
            }
            self.local_lib = crate::ofl::local_dir().map(|d| crate::ofl::scan(&d)).unwrap_or_default();
            if let Some(p) = last {
                // ready in the catalog: add it to the stage or give it to the selected lights
                self.ofl_pick = Some((p, 0));
                self.search.clear();
            }
            self.status = if errors.is_empty() {
                t(&format!("Importate {} fixture nella libreria locale: scegline una nel catalogo per aggiungerla al palco o per sostituire il modello dei fari selezionati.", done))
            } else {
                t(&format!("Importate {} fixture; errori: {}", done, errors.join("; ")))
            };
            return;
        }
        if open && !cancel {
            self.local_import = Some(items);
        }
    }
}
