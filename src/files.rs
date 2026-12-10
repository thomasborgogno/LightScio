//! Project files: new / open / save, the "unsaved changes" questions, relinking
//! the audio tracks and exporting the MIDI control track.

use crate::analysis::{self, Progress, ProgressHandle};
use crate::app::*;
use crate::autoshow;
use crate::jobs::apply_analysis;
use crate::i18n::ts;
use crate::model::*;
use egui::RichText;
use std::sync::{Arc, Mutex};

impl App {
    fn project_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&self.project)
            .unwrap_or_default()
            .hash(&mut h);
        h.finish()
    }

    /// The current project state is the saved one (no unsaved changes).
    pub fn mark_saved(&mut self) {
        self.saved_hash = self.project_hash();
        // an older file just got its admin code: still to be saved
        if std::mem::take(&mut self.project.new_web_code) {
            self.saved_hash = !self.saved_hash;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.project_hash() != self.saved_hash
    }

    /// Intercept the window close: with unsaved changes ask what to do first.
    pub fn handle_close(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() || self.force_close {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.is_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        if !self.confirm_close {
            return;
        }
        let (mut save, mut discard, mut cancel) = (false, false, false);
        egui::Window::new(ts("Modifiche non salvate"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(ts(
                    "Ci sono modifiche non salvate al progetto. Vuoi salvarle prima di uscire?",
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    save = ui
                        .button(RichText::new(ts("💾 Salva ed esci")).strong())
                        .clicked();
                    discard = ui.button(ts("Esci senza salvare")).clicked();
                    cancel = ui.button(ts("Annulla")).clicked();
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if save {
            self.save(false);
            // a cancelled "save as" dialog leaves the changes unsaved: stay open
            if !self.is_dirty() {
                discard = true;
            }
        }
        if discard {
            self.force_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancel {
            self.confirm_close = false;
        }
    }

    pub fn new_project(&mut self) {
        self.reset_session();
        self.project = Project::default();
        self.path = None;
        self.push_project();
        self.mark_saved();
        self.status =
            ts("Nuovo progetto: aggiungi i fari (scheda Fari e palco) e i brani (scheda Brani)")
                .into();
    }

    pub fn load_demo(&mut self) {
        self.reset_session();
        let (p, a, pk) = demo_project();
        self.project = p;
        self.path = None;
        if a.is_some() {
            self.player.set_buffer(a);
            self.audio_for = Some(0);
            self.waves.insert(0, pk);
        }
        self.push_project();
        self.mark_saved();
        self.status = ts("Progetto demo caricato").into();
    }

    /// File ▸ New / Open / Demo: with unsaved changes ask first.
    pub fn request_action(&mut self, a: FileAction) {
        if self.screenshot.is_none() && self.is_dirty() {
            self.confirm_action = Some(a);
        } else {
            self.run_action(a);
        }
    }

    fn run_action(&mut self, a: FileAction) {
        match a {
            FileAction::New => self.new_project(),
            FileAction::Open => self.open_dialog(),
            FileAction::Demo => self.load_demo(),
        }
    }

    /// "Unsaved changes" question before replacing the project.
    pub fn ui_confirm_action(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm_action else { return };
        let (mut save, mut discard, mut cancel) = (false, false, false);
        egui::Window::new(ts("Modifiche non salvate"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(ts("Ci sono modifiche non salvate al progetto. Vuoi salvarle prima di continuare?"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    save = ui.button(RichText::new(ts("💾 Salva e continua")).strong()).clicked();
                    discard = ui.button(ts("Continua senza salvare")).clicked();
                    cancel = ui.button(ts("Annulla")).clicked();
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if save {
            self.save(false);
            // a cancelled "save as" dialog leaves the changes unsaved: stay here
            discard = !self.is_dirty();
        }
        if discard {
            self.confirm_action = None;
            self.run_action(action);
        } else if cancel {
            self.confirm_action = None;
        }
    }

    pub fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(ts("Show luci"), &["luci", "json"])
            .pick_file()
        {
            match load_project(&p) {
                Ok(pr) => {
                    self.reset_session();
                    self.project = pr;
                    self.path = Some(p.clone());
                    self.push_project();
                    self.mark_saved();
                    self.enter_auto_live();
                    self.status = crate::i18n::t(&format!("Aperto {}", p.display()));
                    let missing = self
                        .project
                        .songs
                        .iter()
                        .flat_map(|s| &s.tracks)
                        .filter(|t| !crate::relink::track_available(&t.path))
                        .count();
                    if missing > 0 {
                        self.status = crate::i18n::t(&format!(
                            "Aperto {}: {} tracce audio non trovate su questo computer (le luci funzionano comunque; File ▸ Ricollega tracce…)",
                            p.display(),
                            missing
                        ));
                    }
                }
                Err(e) => self.status = e,
            }
        }
    }

    /// "Ricollega tracce": pick the new folder with the audio files and re-point
    /// every track of every song to it (matching by file name and parent folders).
    pub fn relink_dialog(&mut self) {
        let Some(root) = rfd::FileDialog::new()
            .set_title(ts(
                "Scegli la cartella che contiene gli MP3 (anche con sottocartelle)",
            ))
            .pick_folder()
        else {
            return;
        };
        self.stop();
        let rep = crate::relink::relink(&mut self.project.songs, &root);
        self.invalidate_jobs();
        self.reset_audio();
        self.push_project();
        self.status = if rep.missing == 0 {
            crate::i18n::t(&format!("Tracce ricollegate: {} aggiornate, {} già a posto. Salva il progetto per mantenerle.", rep.relinked, rep.already_ok))
        } else {
            crate::i18n::t(&format!(
                "Tracce ricollegate: {} aggiornate, {} già a posto, {} non trovate in questa cartella",
                rep.relinked, rep.already_ok, rep.missing
            ))
        };
    }

    pub fn save(&mut self, as_new: bool) {
        let path = if as_new || self.path.is_none() {
            rfd::FileDialog::new()
                .add_filter(ts("Show luci"), &["luci"])
                .set_file_name(crate::i18n::t(&format!("{}.luci", self.project.name)))
                .save_file()
        } else {
            self.path.clone()
        };
        if let Some(p) = path {
            if let Err(e) = self.write_project(p) {
                self.status = e;
            }
        }
    }

    /// Save the project into `p`, which becomes the open file. The error is a message for people.
    pub fn write_project(&mut self, p: std::path::PathBuf) -> Result<(), String> {
        let text = serde_json::to_string(&self.project).map_err(|e| crate::i18n::t(&format!("Impossibile salvare: {e}")))?;
        std::fs::write(&p, text).map_err(|e| crate::i18n::t(&format!("Impossibile salvare: {e}")))?;
        self.status = crate::i18n::t(&format!("Salvato in {}", p.display()));
        self.path = Some(p);
        self.mark_saved();
        Ok(())
    }

    pub fn export_midi(&mut self, all: bool) {
        // the musicians' files that were left out, by song
        let warn = |song: &str, w: &[String]| w.iter().map(|w| format!("{song}: {w}")).collect::<Vec<_>>();
        let (mut msg, warnings) = if all {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            let (mut n, mut merged, mut warnings) = (0, 0, vec![]);
            for s in &self.project.songs {
                let ex = crate::midi::export_song(s, &self.project.settings);
                warnings.extend(warn(&s.name, &ex.warnings));
                if std::fs::write(dir.join(format!("{:02} {}.mid", s.program, crate::midi::export_name(s, &ex))), ex.bytes).is_ok() {
                    n += 1;
                    merged += (ex.merged > 0) as usize;
                }
            }
            let msg = if merged > 0 {
                crate::i18n::t(&format!("Esportati {n} file MIDI in {} ({merged} con le parti dei musicisti)", dir.display()))
            } else {
                crate::i18n::t(&format!("Esportati {n} file MIDI in {}", dir.display()))
            };
            (msg, warnings)
        } else {
            let Some(s) = self.cur_song() else { return };
            let ex = crate::midi::export_song(s, &self.project.settings);
            let warnings = ex.warnings.clone();
            let default = format!("{}.mid", crate::midi::export_name(s, &ex));
            let Some(p) = rfd::FileDialog::new().add_filter(ts("MIDI"), &["mid"]).set_file_name(default).save_file() else {
                return;
            };
            let msg = match std::fs::write(&p, ex.bytes) {
                Ok(()) if ex.merged > 0 => crate::i18n::t(&format!(
                    "Traccia MIDI salvata ({} eventi delle luci + {} file dei musicisti) in {}",
                    ex.events.len(),
                    ex.merged,
                    p.display()
                )),
                Ok(()) => crate::i18n::t(&format!("Traccia MIDI salvata ({} eventi) in {}", ex.events.len(), p.display())),
                Err(e) => crate::i18n::t(&format!("Impossibile salvare il MIDI: {e}")),
            };
            (msg, warnings)
        };
        if !warnings.is_empty() {
            msg = format!("{msg} · ⚠ {}", warnings.join(" · "));
        }
        self.status = msg;
    }
}

pub fn load_project(p: &std::path::Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(p)
        .map_err(|e| crate::i18n::t(&format!("Impossibile aprire {}: {e}", p.display())))?;
    parse_project(&text)
}

/// A project from the text of its file (also one sent by the control web app).
pub fn parse_project(text: &str) -> Result<Project, String> {
    let mut pr: Project = serde_json::from_str(text)
        .map_err(|e| crate::i18n::t(&format!("File non valido: {e}")))?;
    pr.new_web_code = !text.contains("\"web_code\"");
    pr.fix();
    Ok(pr)
}

pub fn demo_project() -> (Project, Option<Arc<analysis::AudioBuf>>, Vec<Vec<f32>>) {
    let mut p = Project {
        name: ts("Show demo").into(),
        ..Project::default()
    };
    crate::demo::demo_rig(&mut p);
    let mut song = Song::new(ts("Brano demo (sintetico)"), 0);
    song.tracks = crate::demo::demo_tracks();
    let prog: ProgressHandle = Arc::new(Mutex::new(Progress::default()));
    let mut audio = None;
    let mut peaks = vec![];
    if let Ok(out) = analysis::load_song(&song.tracks, true, 4, &prog) {
        audio = Some(out.audio);
        peaks = out.peaks;
        if let Some(a) = out.analysis {
            apply_analysis(&mut song, a);
        }
        let (c, h) = autoshow::generate(&song, &autoshow::Layout::of(&p, &crate::catalog::builtin()));
        song.cues = c;
        song.hits = h;
    }
    p.songs.push(song);
    p.fix();
    (p, audio, peaks)
}


#[cfg(test)]
mod code_tests {
    use super::*;

    #[test]
    fn the_admin_code_is_kept_with_the_project() {
        let dir = std::env::temp_dir().join(format!("lightscio-code-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a saved project keeps its code
        let mut p = Project::default();
        p.settings.web_code = "123456".into();
        let saved = dir.join("nuovo.luci");
        std::fs::write(&saved, serde_json::to_string(&p).unwrap()).unwrap();
        let back = load_project(&saved).unwrap();
        assert_eq!(back.settings.web_code, "123456");
        assert!(!back.new_web_code);
        // a file of an older version gets a new code of six digits, to be saved
        let mut v = serde_json::to_value(&p).unwrap();
        v["settings"].as_object_mut().unwrap().remove("web_code");
        let old = dir.join("vecchio.luci");
        std::fs::write(&old, v.to_string()).unwrap();
        let back = load_project(&old).unwrap();
        assert!(back.new_web_code);
        assert!(back.settings.web_code.len() == 6 && back.settings.web_code.chars().all(|c| c.is_ascii_digit()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
