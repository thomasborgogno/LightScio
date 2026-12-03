//! "Adatta show esistente": import the songs and the show of another project
//! into this one (which has a different lighting rig), mapping the effects of
//! the old fixture groups onto the groups of this rig. The other file is
//! never modified.

use crate::app::*;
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
    /// Rack mode: called when a project is opened. Goes to Live and arms the
    /// automatic connection of the remembered MIDI input and DMX interface.
    pub fn enter_auto_live(&mut self) {
        if !self.project.settings.auto_live {
            return;
        }
        self.tab = Tab::Live;
        self.midi_user_off = false;
        let dmx = self.project.settings.dmx_port.clone();
        if !dmx.is_empty() {
            self.dmx_choice = dmx.clone();
            if let Ok(mut s) = self.shared.lock() {
                // the DMX thread retries every 2 s until the interface is plugged in
                s.dmx.port = Some(dmx);
            }
        }
        self.last_auto_check = None;
        self.status = ts("Avvio automatico in Live: collego MIDI e DMX appena sono disponibili").into();
    }

    /// Rack mode watcher (every 2 s): connect the MIDI input when it appears,
    /// drop the connection when the device disappears, reconnect when it is back.
    pub fn auto_live_tick(&mut self) {
        if !self.project.settings.auto_live || self.screenshot.is_some() {
            return;
        }
        if self.last_auto_check.map(|t| t.elapsed() < std::time::Duration::from_secs(2)).unwrap_or(false) {
            return;
        }
        self.last_auto_check = Some(std::time::Instant::now());
        let ports = crate::midi::MidiIn::ports();
        self.midi_ports = ports.clone();
        if self.midi.conn.is_some() {
            if !ports.contains(&self.midi.port_name) {
                let gone = self.midi.port_name.clone();
                self.midi.disconnect();
                self.status = t(&format!("Ingresso MIDI «{}» scollegato: lo ricollego appena torna", gone));
            }
            return;
        }
        if self.midi_user_off || ports.is_empty() {
            return;
        }
        let saved = self.project.settings.midi_port.clone();
        // same name, or same name without the number Windows sometimes appends
        let base = |s: &str| s.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').to_lowercase();
        let pick = ports
            .iter()
            .find(|p| **p == saved)
            .or_else(|| if saved.is_empty() { None } else { ports.iter().find(|p| base(p) == base(&saved)) })
            .or_else(|| if self.project.settings.any_midi_port || saved.is_empty() { ports.first() } else { None })
            .cloned();
        if let Some(p) = pick {
            self.midi_choice = p.clone();
            self.midi.connect(&p, self.shared.clone());
            if self.midi.conn.is_some() {
                self.status = t(&format!("In ascolto su «{}» (avvio automatico)", p));
            }
        }
    }

    /// "Avvio automatico" box in the Live tab.
    pub fn ui_autostart(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(ts("Avvio automatico (computer in rack)")).strong());
        let s = &mut self.project.settings;
        ui.checkbox(&mut s.auto_live, ts("All'apertura di questo show vai in Live e collega MIDI e DMX da solo"))
            .on_hover_text(ts("Si collega appena le interfacce sono disponibili e si ricollega se vengono staccate e riattaccate"));
        ui.add_enabled_ui(s.auto_live, |ui| {
            ui.checkbox(&mut s.any_midi_port, ts("Se la porta MIDI ricordata non c'è, usa la prima disponibile"));
        });
        let none = ts("nessuna");
        ui.label(
            RichText::new(t(&format!(
                "Ricordati: MIDI «{}», canale {}, DMX «{}»",
                if s.midi_port.is_empty() { none } else { s.midi_port.as_str() },
                if s.midi_channel == 0 { ts("tutti").to_string() } else { s.midi_channel.to_string() },
                if s.dmx_port.is_empty() { none } else { s.dmx_port.as_str() }
            )))
            .size(11.0)
            .color(Color32::GRAY),
        );
        // start at login with this show
        let saved_path = self.path.clone();
        let at_login = match (&self.autostart_show, &saved_path) {
            (Some(a), Some(p)) => a == p,
            _ => false,
        };
        let mut want = at_login;
        let resp = ui.add_enabled(saved_path.is_some(), egui::Checkbox::new(&mut want, ts("Avvia LightSciò all'accensione del computer con questo show")));
        if saved_path.is_none() {
            resp.on_hover_text(ts("Salva prima il progetto"));
        }
        if want != at_login {
            let r = if want { crate::autostart::enable(saved_path.as_deref().unwrap_or(std::path::Path::new(""))) } else { crate::autostart::disable() };
            match r {
                Ok(()) => {
                    if want && !self.project.settings.auto_live {
                        self.project.settings.auto_live = true;
                    }
                    self.status = if want { ts("All'accensione si aprirà questo show in Live. Salva il progetto per ricordare le impostazioni.") } else { ts("Avvio all'accensione disattivato") }.into();
                }
                Err(e) => self.status = t(&format!("Impossibile impostare l'avvio automatico: {}", e)),
            }
            self.autostart_show = crate::autostart::current();
        } else if let (Some(a), false) = (&self.autostart_show, at_login) {
            ui.label(RichText::new(t(&format!("All'accensione si apre un altro show: {}", a.display()))).size(11.0).color(Color32::GRAY));
        }
        ui.label(
            RichText::new(ts("Per un computer in rack conviene anche: accesso automatico dell'utente e sospensione disattivata nelle impostazioni del sistema."))
                .size(10.5)
                .color(Color32::GRAY),
        );
    }

    /// Save stage + fixtures (+ custom fixture models) to a .lucirig file.
    pub fn export_rig(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter(ts("Setup luci"), &["lucirig"])
            .set_file_name(format!("{} - setup.lucirig", self.project.name))
            .save_file()
        else {
            return;
        };
        let pr = &self.project;
        let rig = Rig { stage: pr.stage.clone(), custom_defs: pr.custom_defs.clone(), fixtures: pr.fixtures.clone(), groups: pr.groups.clone(), positions: pr.positions.clone() };
        match serde_json::to_string_pretty(&rig).map_err(|e| e.to_string()).and_then(|txt| std::fs::write(&p, txt).map_err(|e| e.to_string())) {
            Ok(()) => self.status = t(&format!("Setup luci salvato in {}", p.display())),
            Err(e) => self.status = t(&format!("Impossibile salvare il setup: {}", e)),
        }
    }

    /// Choose a .lucirig (or a .luci show, to take its lights) to import.
    pub fn pick_rig_import(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter(ts("Setup luci o show"), &["lucirig", "luci", "json"]).pick_file() else { return };
        let rig = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|text| {
            serde_json::from_str::<Rig>(&text).or_else(|_| {
                serde_json::from_str::<Project>(&text)
                    .map(|pr| Rig { stage: pr.stage, custom_defs: pr.custom_defs, fixtures: pr.fixtures, groups: pr.groups, positions: pr.positions })
                    .map_err(|e| e.to_string())
            })
        });
        match rig {
            Ok(r) => {
                let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if self.project.fixtures.is_empty() {
                    self.apply_rig(r, true, &name);
                } else {
                    self.rig_import = Some((r, name));
                }
            }
            Err(e) => self.status = t(&format!("File non valido: {}", e)),
        }
    }

    fn apply_rig(&mut self, r: Rig, replace: bool, name: &str) {
        for d in r.custom_defs {
            if let Some(x) = self.project.custom_defs.iter_mut().find(|x| x.id == d.id) {
                *x = d;
            } else {
                self.project.custom_defs.push(d);
            }
        }
        let n = r.fixtures.len();
        if replace {
            // hand-set channels of the scenes stay only on the same light (same id and model)
            let old: Vec<(u32, String)> = self.project.fixtures.iter().map(|f| (f.id, f.def_id.clone())).collect();
            let same = |id: u32| r.fixtures.iter().any(|f| f.id == id && old.iter().any(|o| o.0 == id && o.1 == f.def_id));
            for s in &mut self.project.songs {
                for c in &mut s.cues {
                    c.channels.retain(|x| same(x.fixture));
                }
            }
            self.project.stage = r.stage;
            self.project.fixtures = r.fixtures;
            self.project.groups = r.groups;
            self.project.positions = r.positions;
            self.manual = Default::default();
        } else {
            // groups: same name and kind -> the existing one, otherwise a new group
            let mut gmap = std::collections::HashMap::new();
            for g in &r.groups {
                let found = self.project.groups.iter().find(|x| x.kind == g.kind && x.label() == g.label()).map(|x| x.id);
                let id = match found {
                    Some(id) => id,
                    None if r.fixtures.iter().any(|f| f.group == g.id) => self.project.add_group(g.name.clone(), g.kind),
                    None => continue,
                };
                gmap.insert(g.id, id);
            }
            // add after the current ones: new ids, DMX addresses after the last used one
            let addr = self.project.next_address(&self.catalog);
            let first = r.fixtures.iter().map(|f| f.address).min().unwrap_or(1);
            let mut fmap = std::collections::HashMap::new();
            for mut f in r.fixtures {
                let id = self.project.next_id;
                self.project.next_id += 1;
                fmap.insert(f.id, id);
                f.id = id;
                f.address = (addr + (f.address - first)).min(512);
                f.group = gmap.get(&f.group).copied().unwrap_or_else(|| self.project.ensure_group(GroupKind::Extra));
                self.project.fixtures.push(f);
            }
            for mut pos in r.positions {
                pos.aims.retain_mut(|a| match fmap.get(&a.fixture) {
                    Some(id) => {
                        a.fixture = *id;
                        true
                    }
                    None => false,
                });
                match self.project.positions.iter_mut().find(|x| x.name == pos.name) {
                    // a position with the same name gets the new heads too
                    Some(x) => x.aims.extend(pos.aims),
                    None => {
                        pos.id = self.project.new_position_id();
                        self.project.positions.push(pos);
                    }
                }
            }
        }
        self.project.fix();
        self.sel_set.clear();
        self.sel_fixture = None;
        self.push_project();
        self.status = t(&format!("Importati {} fari dal setup «{}»", n, name));
    }

    /// Ask whether to replace the current lights or add the imported ones.
    pub fn ui_rig_import(&mut self, ctx: &egui::Context) {
        let Some((rig, name)) = self.rig_import.take() else { return };
        let mut choice: Option<bool> = None;
        let mut cancel = false;
        egui::Window::new(ts("Importa setup luci")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(t(&format!("Il setup «{}» contiene {} fari. Questo progetto ne ha già {}.", name, rig.fixtures.len(), self.project.fixtures.len())));
            ui.horizontal(|ui| {
                if ui.button(RichText::new(ts("Sostituisci i fari attuali")).strong()).clicked() {
                    choice = Some(true);
                }
                if ui.button(ts("Aggiungi a quelli attuali")).clicked() {
                    choice = Some(false);
                }
                if ui.button(ts("Annulla")).clicked() {
                    cancel = true;
                }
            });
            ui.label(RichText::new(ts("Sostituendo, anche le misure del palco vengono prese dal setup.")).size(11.0).color(Color32::GRAY));
        });
        match choice {
            Some(replace) => self.apply_rig(rig, replace, &name),
            None if !cancel => self.rig_import = Some((rig, name)),
            None => {}
        }
    }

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
