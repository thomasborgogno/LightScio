//! Lighting setup files (`.lucirig`): export the stage, lights, groups and
//! saved positions of the project, and import them (replacing or adding to the
//! current lights) from a setup file or from another show.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use egui::{Color32, RichText};

impl App {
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

    fn apply_rig(&mut self, mut r: Rig, replace: bool, name: &str) {
        // Models: ids of custom models are not unique across projects, so a model with
        // the id of one already here but other contents comes in under a new id.
        let mut renamed = std::collections::HashMap::new();
        for mut d in std::mem::take(&mut r.custom_defs) {
            match self.project.custom_defs.iter().find(|x| x.id == d.id) {
                Some(x) if *x == d => continue,
                Some(_) => {
                    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
                    let new_id = format!("{}-{:x}-{}", d.id, nanos, renamed.len());
                    renamed.insert(d.id.clone(), new_id.clone());
                    d.id = new_id;
                }
                None => {}
            }
            self.project.custom_defs.push(d);
        }
        for f in &mut r.fixtures {
            if let Some(n) = renamed.get(&f.def_id) {
                f.def_id = n.clone();
            }
        }
        let n = r.fixtures.len();
        if replace {
            // hand-set channels of the scenes stay only on the same light (same id and model)
            let old: Vec<(u32, String)> = self.project.fixtures.iter().map(|f| (f.id, f.def_id.clone())).collect();
            let same = |id: u32| r.fixtures.iter().any(|f| f.id == id && old.iter().any(|o| o.0 == id && o.1 == f.def_id));
            // saved positions are recalled by name in the new setup (or dropped)
            let old_positions = std::mem::take(&mut self.project.positions);
            for s in &mut self.project.songs {
                for c in &mut s.cues {
                    c.channels.retain(|x| same(x.fixture));
                    for l in &mut c.looks {
                        l.position = l
                            .position
                            .and_then(|pid| old_positions.iter().find(|p| p.id == pid))
                            .and_then(|o| r.positions.iter().find(|p| p.name == o.name))
                            .map(|p| p.id);
                    }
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
}
