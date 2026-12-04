//! The fixture catalog (left panel of the rig tab): generic models, favourites,
//! the Open Fixture Library, the local library with its import dialog, and the
//! editor of custom models.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use egui::{Color32, RichText};

const MAX_RESULTS: usize = 200;

impl App {
    pub fn all_defs(&self) -> Vec<FixtureDef> {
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
    pub fn picked_def(&mut self) -> Option<FixtureDef> {
        if let Some((path, mode)) = self.ofl_pick.clone() {
            let entry = self.ofl_cache.entry(path.clone()).or_insert_with(|| crate::ofl::load(&path));
            return entry.as_ref().ok().and_then(|v| v.get(mode).or(v.first()).cloned());
        }
        self.project.custom_defs.iter().chain(&self.favorites).chain(&self.catalog).find(|d| d.id == self.catalog_pick).cloned()
    }

    pub fn catalog_panel(&mut self, ui: &mut egui::Ui) {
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
            egui::ScrollArea::vertical().max_height(200.0).id_salt("ch_list").show(ui, |ui| crate::ui::fixture_info::channels_ui(ui, "cat_ch", &d));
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
                if d.custom && self.project.custom_defs.iter().any(|x| x.id == d.id) && ui.button(ts("✏ Modifica")).on_hover_text(ts("Modifica questo modello: vale per tutti i fari del progetto che lo usano")).clicked() {
                    self.edit_def = Some(d.clone());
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
                no_pan_fine: false,
                no_tilt_fine: false,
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

    pub fn def_editor(&mut self, ctx: &egui::Context) {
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
                    if d.has(ChannelKind::PanFine) || d.has(ChannelKind::TiltFine) {
                        ui.label(ts("Non usare il canale fine"));
                        ui.horizontal(|ui| {
                            let tip = ts("Per le teste che sul canale fine vanno a scatti: il canale fine resta a 0 e la posizione la dà solo il canale normale (a passi di circa un grado, ma regolari).");
                            if d.has(ChannelKind::PanFine) {
                                ui.checkbox(&mut d.no_pan_fine, ts("Pan")).on_hover_text(tip);
                            }
                            if d.has(ChannelKind::TiltFine) {
                                ui.checkbox(&mut d.no_tilt_fine, ts("Tilt")).on_hover_text(tip);
                            }
                        });
                        ui.end_row();
                    }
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
                // unique across projects too: lighting setups can be imported from other shows
                let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
                d.id = format!("custom-{:x}", nanos);
            }
            // channels set by hand follow the edited channel list
            self.install_def(&d, &[]);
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

    /// Choose OFL fixture files to copy into the local library.
    pub fn pick_local_import(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter(ts("Fixture Open Fixture Library"), &["json"]).pick_files() else { return };
        let mut items: Vec<crate::ofl::ImportItem> = files.iter().flat_map(|p| crate::ofl::read_import(p)).collect();
        crate::ofl::prepare_import(&mut items);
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
                                let again = it.replaces;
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

impl App {
    /// Models saved in a project by an older version lack what the preview and the
    /// generators need (e.g. the slots of the gobo wheel): read them again from the
    /// library they came from. The channels set by hand follow (see `install_def`).
    pub fn upgrade_models(&mut self) {
        let old: Vec<String> = self.project.custom_defs.iter().filter(|d| d.needs_slot_data()).map(|d| d.id.clone()).collect();
        let mut names = vec![];
        for id in old {
            let Some(path) = crate::ofl::path_of_id(&id) else { continue };
            let Some(new) = crate::ofl::load(&path).ok().and_then(|v| v.into_iter().find(|d| d.id == id)) else { continue };
            self.install_def(&new, &[]);
            names.push(new.name);
        }
        if !names.is_empty() {
            self.status = t(&format!("Modelli aggiornati dalla libreria: {}", names.join(", ")));
        }
    }
}
