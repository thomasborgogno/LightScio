//! The control web app seen from the window: starting and stopping its server, the
//! commands it queues, the snapshot it shows, and its box in the Live tab.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use crate::web::{web_lock, SaveMode, WebCmd, WebServer};
use egui::{Color32, RichText};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The file of "save as new project": `name`.luci next to the open project (or in the home
/// folder). Never an existing file, never a path given by the phone.
pub fn new_project_path(current: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || " -_().,'".contains(*c)).collect();
    let clean = clean.trim().trim_matches('.').trim();
    if clean.is_empty() {
        return Err(ts("Scrivi un nome per il nuovo progetto").into());
    }
    let dir = match current.and_then(|p| p.parent()) {
        Some(d) => d.to_path_buf(),
        None => std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).ok_or_else(|| ts("Non so in che cartella salvare").to_string())?,
    };
    let p = dir.join(format!("{clean}.luci"));
    if p.exists() {
        return Err(t(&format!("Esiste già un file «{}»: scegli un altro nome", p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())));
    }
    Ok(p)
}

impl App {
    /// Start / stop the server as the project asks, carry out the commands of the phones
    /// and refresh what they see. Called every frame.
    pub fn web_tick(&mut self, ctx: &egui::Context) {
        // a screenshot never opens the network, unless LUCI_WEB asks for it (automated checks)
        let want = self.project.settings.web_remote && (self.screenshot.is_none() || std::env::var_os("LUCI_WEB").is_some());
        let port = self.project.settings.web_port;
        if !want || self.web_server.as_ref().is_some_and(|s| s.requested != port) {
            self.web_server = None;
            if self.calib.as_ref().is_some_and(|c| c.from_web) {
                self.calib_cancel();
            }
            if !want {
                self.web_error = None;
                self.web_save_pending = None;
                self.web_pos = None;
                return;
            }
        }
        if self.web_server.is_none() {
            if self.web_error.as_ref().is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(5)) {
                return;
            }
            match WebServer::start(port, self.shared.clone(), self.web.clone(), ctx.clone()) {
                Ok(s) => {
                    self.web_server = Some(s);
                    self.web_error = None;
                }
                Err(e) => {
                    self.web_error = Some((t(&format!("Impossibile avviare la web app sulla porta {}: {}", port, e)), Instant::now()));
                    return;
                }
            }
        }
        let cmds = std::mem::take(&mut web_lock(&self.web).cmds);
        let mut acted = !cmds.is_empty();
        for c in cmds {
            self.web_cmd(c);
        }
        // the show started: the heads go back to it (the changes stay)
        if self.web_pos.is_some() && self.is_playing() {
            self.web_pos = None;
            self.web_edited();
            self.web_say(ts("Lo show è partito: modifica della posizione chiusa").into(), true);
            acted = true;
        }
        if acted || self.web_snap_at.elapsed() > Duration::from_millis(300) {
            self.web_snap_at = Instant::now();
            if self.web_dirty.1.elapsed() > Duration::from_secs(2) || acted {
                self.web_dirty = (self.is_dirty(), Instant::now());
                let host = crate::web::local_ip().map(|ip| ip.to_string()).unwrap_or_else(|| "localhost".into());
                self.web_url = format!("http://{host}:{}", self.web_server.as_ref().map(|s| s.port).unwrap_or(port));
            }
            let snap = self.web_snapshot();
            web_lock(&self.web).snapshot = snap;
        }
    }

    fn web_say(&mut self, text: String, error: bool) {
        self.web_msg = (self.web_msg.0 + 1, text, error);
    }

    fn web_cmd(&mut self, c: WebCmd) {
        match c {
            WebCmd::MidiConnect(p) => {
                self.midi_choice = p.clone();
                self.midi.connect(&p, self.shared.clone());
                if self.midi.conn.is_some() {
                    self.project.settings.set_midi_port(p);
                    self.midi_user_off = false;
                } else {
                    let e = t(&self.midi.error);
                    self.web_say(e, true);
                }
            }
            WebCmd::MidiDisconnect => {
                self.midi.disconnect();
                self.midi_user_off = true;
            }
            WebCmd::MidiChannel(ch) => {
                self.project.settings.midi_channel = ch;
                self.push_project();
            }
            WebCmd::RefreshPorts => {
                self.midi_ports = crate::midi::MidiIn::ports();
                self.dmx_ports = crate::dmx::ports();
            }
            WebCmd::DmxConnect(port) => {
                self.project.settings.set_dmx_port(port.clone());
                self.dmx_choice = port.clone();
                self.push_project();
                crate::live::lock(&self.shared).dmx.port = Some(port);
            }
            WebCmd::DmxDisconnect => crate::live::lock(&self.shared).dmx.port = None,
            WebCmd::RackMode(on) => self.set_rack_mode(on),
            WebCmd::CalibStart(ids) => {
                let heads: Vec<u32> = ids
                    .into_iter()
                    .filter(|id| self.project.fixtures.iter().find(|f| f.id == *id).and_then(|f| self.project.def(&self.catalog, &f.def_id)).is_some_and(|d| d.kind.is_moving()))
                    .collect();
                if heads.is_empty() {
                    self.web_say(ts("Nessuna testa mobile scelta").into(), true);
                } else {
                    self.calib_cancel();
                    self.web_pos = None;
                    self.web_save_pending = None;
                    self.calib_start(heads, true);
                }
            }
            WebCmd::CalibAnswer(d) => {
                if self.calib.as_ref().is_some_and(|c| c.from_web) && self.calib_answer(d) {
                    self.web_save_pending = Some("calib");
                    self.status = ts("Orientamento delle teste trovato dal telefono").into();
                }
            }
            WebCmd::CalibCancel => {
                if self.calib.as_ref().is_some_and(|c| c.from_web) {
                    self.calib_cancel();
                }
            }
            WebCmd::Save { mode, name } => self.web_save(mode, &name),
            WebCmd::SaveAsk => self.web_save_pending = Some("edit"),
            WebCmd::PosOpen(id) => {
                if !self.web_can_edit() {
                    return;
                }
                match self.project.position(id).cloned() {
                    Some(p) => {
                        self.calib_cancel();
                        self.web_pos = Some((id, p));
                    }
                    None => self.web_say(ts("Posizione non trovata").into(), true),
                }
            }
            WebCmd::PosNudge { ids, right, back } => {
                if !self.web_can_edit() {
                    return;
                }
                let Some(pi) = self.web_pos.as_ref().and_then(|(id, _)| self.project.positions.iter().position(|p| p.id == *id)) else { return };
                let ranges: Vec<(u32, f32, f32)> = self
                    .project
                    .fixtures
                    .iter()
                    .map(|f| {
                        let d = self.project.def(&self.catalog, &f.def_id);
                        (f.id, d.map(|d| d.pan_range).unwrap_or(540.0), d.map(|d| d.tilt_range).unwrap_or(270.0))
                    })
                    .collect();
                let mut moved = vec![];
                for a in self.project.positions[pi].aims.iter_mut().filter(|a| ids.is_empty() || ids.contains(&a.fixture)) {
                    let (pr, tr) = ranges.iter().find(|r| r.0 == a.fixture).map(|r| (r.1, r.2)).unwrap_or((540.0, 270.0));
                    // a positive pan moves the beam to the right while it points towards the
                    // audience, to the left while it points towards the back
                    let right = if a.tilt < 0.0 { -right } else { right };
                    let round = |v: f32| (v * 100.0).round() / 100.0;
                    a.pan = round((a.pan + right).clamp(-pr / 2.0, pr / 2.0));
                    a.tilt = round((a.tilt - back).clamp(-tr / 2.0, tr / 2.0));
                    moved.push(a.fixture);
                }
                self.project.retarget_aims(pi, &moved);
                self.push_project();
            }
            WebCmd::PosRevert => {
                if let Some((id, before)) = self.web_pos.clone() {
                    if let Some(p) = self.project.positions.iter_mut().find(|p| p.id == id) {
                        *p = before;
                        self.push_project();
                    }
                }
            }
            WebCmd::PosClose => {
                if self.web_pos.take().is_some() {
                    self.web_edited();
                }
            }
            WebCmd::FixtureMove(moves) => {
                if !self.web_can_edit() {
                    return;
                }
                let st = self.project.stage.clone();
                let hw = st.width / 2.0;
                let zmax = st.truss_front.max(st.truss_back).max(3.0) + 3.0;
                for (id, x, y, z) in moves {
                    let Some(f) = self.project.fixtures.iter_mut().find(|f| f.id == id) else {
                        self.web_say(ts("Faro non trovato").into(), true);
                        continue;
                    };
                    // the same limits as the plan of the window
                    f.x = x.clamp(-hw - 0.5, hw + 0.5);
                    f.y = y.clamp(-0.5, st.depth + 0.3);
                    f.z = z.clamp(0.0, zmax);
                }
                // the saved positions follow at once, not at the next frame
                self.follow_rig_moves();
                self.push_project();
            }
            WebCmd::ReplaceProject(p) => {
                if self.web_can_edit() {
                    self.web_replace_project(*p);
                }
            }
        }
    }

    /// The project sent from the page takes the place of the open one and is saved over its
    /// file. What belongs to this computer stays: its MIDI / DMX ports and rack mode, the web app being on
    /// (the page would lose LightSciò) and the audio files found here.
    fn web_replace_project(&mut self, mut p: Project) {
        let old = &self.project;
        let here = computer_name();
        for (k, v) in &old.settings.device_ports {
            if k == here {
                p.settings.device_ports.insert(k.clone(), v.clone());
            } else {
                p.settings.device_ports.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        if !p.settings.device_ports.contains_key(here) {
            let ports = old.settings.ports();
            if ports != DevicePorts::default() {
                p.settings.device_ports.insert(here.to_string(), ports);
            }
        }
        p.settings.web_remote = true;
        p.settings.web_port = old.settings.web_port;
        crate::relink::relink_from(&mut p.songs, &old.songs);
        let path = match self.path.clone() {
            Some(path) => path,
            None => match new_project_path(None, &p.name) {
                Ok(path) => path,
                Err(e) => return self.web_say(e, true),
            },
        };
        let name = p.name.clone();
        self.reset_session();
        self.project = p;
        self.push_project();
        match self.write_project(path) {
            Ok(()) => {
                self.status = t(&format!("Progetto sostituito dalla web app: «{}»", name));
                self.web_say(t(&format!("Progetto sostituito: «{}»", name)), false);
            }
            Err(e) => {
                // open but not saved (it counts as changed): the old file is still there
                self.status = e.clone();
                self.web_say(e, true);
            }
        }
        self.enter_auto_live();
    }

    /// Positions and fixtures are not changed while the show plays.
    fn web_can_edit(&mut self) -> bool {
        if self.is_playing() {
            self.web_say(ts("Ferma lo show per modificare posizioni e fari").into(), true);
            return false;
        }
        true
    }

    /// Done changing something from the phone: with unsaved changes it asks how to keep them.
    fn web_edited(&mut self) {
        if self.is_dirty() {
            self.web_save_pending = Some("edit");
        }
    }

    /// Keep an orientation found from the phone: into the open file, into a new one, or not at all.
    fn web_save(&mut self, mode: SaveMode, name: &str) {
        let old = self.path.clone();
        let result = match mode {
            SaveMode::None => {
                self.web_save_pending = None;
                self.web_say(ts("Non salvato: le modifiche valgono finché LightSciò resta aperto").into(), false);
                return;
            }
            SaveMode::Project => match old.clone() {
                Some(p) => self.write_project(p),
                None => Err(ts("Il progetto non è ancora un file: usa «Salva una copia»").into()),
            },
            SaveMode::New => new_project_path(old.as_deref(), name).and_then(|p| self.write_project(p)),
        };
        match result {
            Ok(()) => {
                self.web_save_pending = None;
                let file = self.path.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                let mut msg = t(&format!("Salvato in «{}»", file));
                // the computer may still open the old file when it is switched on
                if mode == SaveMode::New && old.is_some() && self.autostart_show == old {
                    msg.push_str(&t(&format!(" · All'accensione si aprirà ancora «{}»", old.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default())));
                }
                self.web_say(msg, false);
            }
            Err(e) => self.web_say(e, true),
        }
    }

    /// What the page needs from the window (the live part is read by the server itself).
    fn web_snapshot(&self) -> Value {
        let mut fixtures: Vec<&FixtureInstance> = self.project.fixtures.iter().collect();
        fixtures.sort_by_key(|f| (f.address, f.id));
        let group_name = |id: u32| self.project.groups.iter().find(|g| g.id == id).map(|g| g.label()).unwrap_or_default();
        let lights: Vec<Value> = fixtures
            .iter()
            .map(|f| {
                let def = self.project.def(&self.catalog, &f.def_id);
                let n = def.map(|d| d.footprint()).unwrap_or(1);
                let info = def.and_then(|d| d.info.as_deref());
                let model = match info {
                    Some(i) if !i.model.is_empty() => format!("{} {}", i.manufacturer, i.model).trim().to_string(),
                    _ => def.map(|d| d.name.clone()).unwrap_or_else(|| "?".into()),
                };
                json!({
                    "id": f.id,
                    "name": f.name,
                    "group": group_name(f.group),
                    "model": model,
                    "mode": info.map(|i| i.mode.clone()).filter(|m| !m.is_empty()),
                    "channels": n,
                    "start": f.address,
                    "end": f.address + n - 1,
                    "hanging": f.hanging,
                    "moving": def.is_some_and(|d| d.kind.is_moving()),
                    "pan_home": f.pan_home.label(),
                    "pan_invert": f.pan_invert,
                    "tilt_invert": f.tilt_invert,
                    "group_id": f.group,
                    "x": f.x,
                    "y": f.y,
                    "z": f.z,
                })
            })
            .collect();
        let songs: Vec<Value> = self.project.songs.iter().map(|s| json!({"name": s.name, "program": s.program, "scenes": s.cues.iter().map(|c| c.name.clone()).collect::<Vec<_>>()})).collect();
        let calib = self.calib.as_ref().filter(|c| c.from_web).map(|c| {
            let names: Vec<String> = self.project.fixtures.iter().filter(|f| c.ids.contains(&f.id)).map(|f| f.name.clone()).collect();
            json!({"step": c.step, "retry": c.retry, "names": names})
        });
        let positions: Vec<Value> = self
            .project
            .positions
            .iter()
            .map(|p| json!({"id": p.id, "name": p.name, "aims": p.aims.iter().map(|a| json!({"fixture": a.fixture, "pan": a.pan, "tilt": a.tilt, "target": a.target})).collect::<Vec<_>>()}))
            .collect();
        let st = &self.project.stage;
        json!({
            "lang": if crate::i18n::is_english() { "en" } else { "it" },
            "project": self.project.name,
            "file": self.path.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()),
            "unsaved": self.web_dirty.0,
            "can_save": self.path.is_some(),
            "computer": computer_name(),
            "rack_mode": self.project.settings.rack_mode(),
            "new_name": t(&format!("{} (copia)", self.project.name)),
            "midi": {
                "connected": self.midi.conn.is_some(),
                "port": self.midi.port_name,
                "error": if self.midi.error.is_empty() { None } else { Some(t(&self.midi.error)) },
                "ports": self.midi_ports,
                "choice": self.midi_choice,
                "channel": self.project.settings.midi_channel,
            },
            "dmx": {
                "ports": self.dmx_ports.iter().map(|p| json!({"name": p.name, "desc": p.desc})).collect::<Vec<_>>(),
                "choice": self.dmx_choice,
            },
            "songs": songs,
            "lights": lights,
            "calib": calib,
            "stage": {"width": st.width, "depth": st.depth},
            "groups": self.project.groups.iter().filter(|g| self.project.fixtures.iter().any(|f| f.group == g.id)).map(|g| json!({"id": g.id, "name": g.label()})).collect::<Vec<_>>(),
            "positions": positions,
            "pos_edit": self.web_pos.as_ref().map(|(id, _)| *id),
            "save_pending": self.web_save_pending,
            "msg": {"id": self.web_msg.0, "text": self.web_msg.1, "error": self.web_msg.2},
        })
    }

    /// "Controllo da telefono o tablet" box in the Live tab.
    pub fn ui_web_remote(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(ts("Controllo da telefono o tablet")).strong());
        ui.checkbox(&mut self.project.settings.web_remote, ts("Attiva la web app di controllo in rete locale")).on_hover_text(ts(
            "Una pagina per telefono e tablet sulla stessa rete: stato, blackout, luci frontali, scene standard, MIDI e DMX, indirizzi dei fari, orientamento delle teste, posizioni delle teste e fari sul palco (a show fermo), prova senza player. Non modifica brani e scene. Si riattiva a ogni apertura di questo show (salva il progetto per ricordarlo).",
        ));
        ui.horizontal(|ui| {
            ui.label(ts("Scene standard"));
            if ui.button(ts("✏ Veloce…")).on_hover_text(ts("Modifica la scena standard veloce")).clicked() {
                self.standard_edit = Some(true);
            }
            if ui.button(ts("✏ Lenta…")).on_hover_text(ts("Modifica la scena standard lenta")).clicked() {
                self.standard_edit = Some(false);
            }
        });
        if !self.project.settings.web_remote {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(ts("Porta"));
            if ui.add(egui::DragValue::new(&mut self.project.settings.web_port).range(1024..=65535)).changed() {
                self.web_error = None;
            }
        });
        ui.horizontal(|ui| {
            ui.label(ts("Codice admin"));
            let code = &mut self.project.settings.web_code;
            ui.add(egui::TextEdit::singleline(code).desired_width(90.0).font(egui::TextStyle::Monospace)).on_hover_text(ts(
                "Senza questo codice un telefono vede solo il Live (stato, blackout, luci frontali, scene standard). Col codice, sul telefono si attiva la modalità admin: collegamenti, fari, palco e prova senza player. Solo cifre; vuoto = nessun codice. Si salva col progetto.",
            ));
            // digits only: the phone shows the numeric keyboard
            code.retain(|c| c.is_ascii_digit());
            code.truncate(12);
        });
        if let Some((e, _)) = &self.web_error {
            ui.label(RichText::new(e).color(Color32::from_rgb(255, 140, 80)));
            return;
        }
        let Some(server) = &self.web_server else { return };
        if server.port != server.requested {
            ui.label(
                RichText::new(t(&format!(
                    "La porta {} è occupata o riservata da Windows: uso la {}. Se vuoi un indirizzo fisso scegli un'altra porta (ad es. 9000).",
                    server.requested, server.port
                )))
                .size(11.0)
                .color(Color32::from_rgb(255, 170, 90)),
            );
        }
        ui.label(ts("Apri dal browser di un telefono o tablet sulla stessa rete:"));
        let url = self.web_url.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&url).monospace().size(15.0).strong().color(Color32::from_rgb(255, 190, 70)));
            if ui.small_button(ts("Copia")).clicked() {
                ui.ctx().copy_text(url.clone());
            }
        });
        let n = web_lock(&self.web).clients_now();
        ui.label(
            RichText::new(match n {
                0 => ts("Nessun dispositivo collegato").to_string(),
                1 => ts("1 dispositivo collegato").to_string(),
                n => t(&format!("{} dispositivi collegati", n)),
            })
            .size(11.0)
            .color(if n > 0 { Color32::from_rgb(80, 220, 120) } else { Color32::GRAY }),
        );
        ui.label(
            RichText::new(ts("Su Windows, la prima volta consenti l'accesso alle reti private quando il firewall lo chiede. Chiunque sia sulla stessa rete può aprire la pagina."))
                .size(10.5)
                .color(Color32::GRAY),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_project_goes_next_to_the_open_one_and_never_over_a_file() {
        let dir = std::env::temp_dir().join(format!("lightscio-web-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = dir.join("Tour.luci");
        std::fs::write(&open, "{}").unwrap();
        assert_eq!(new_project_path(Some(&open), "Tour orientamento").unwrap(), dir.join("Tour orientamento.luci"));
        // the phone cannot pick another folder
        assert_eq!(new_project_path(Some(&open), "../../x/y").unwrap(), dir.join("xy.luci"));
        assert!(new_project_path(Some(&open), "Tour").is_err(), "exists");
        assert!(new_project_path(Some(&open), " ./ ").is_err(), "empty");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
