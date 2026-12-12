//! Control web app on the local network, for the rack computer of the live: a page for
//! phones and tablets with the live status, blackout, front lights, the standard scenes
//! (fast and slow, over the show when it goes wrong), the MIDI and DMX
//! connections, the list of the lights with their DMX addresses (to set them on the
//! fixtures), the orientation of the moving heads, the saved positions of the moving
//! heads and where the fixtures are on stage (what changes from a concert to the next),
//! and the test without player. It never edits the songs and their scenes; positions and
//! fixtures are changed only while the show is not playing.
//!
//! What lives in the shared state of the output (transport, blackout, standard scenes, DMX status)
//! is read and changed here directly, so it works even when the window is not drawing.
//! Without the admin mode a device shows only the live; the code of the admin mode is checked
//! here (so it is not in the page), and the device remembers it. The network is trusted (it
//! is protected by its password): the other commands are not checked.
//!
//! The rest (MIDI connection, ports, orientation, positions, fixtures, saving) is queued for the window, which
//! also publishes a snapshot of what it knows (`WebState::snapshot`).
//!
//! `POST /api/project` replaces the open project with the file sent (the project updated on
//! another computer, for the computer in the rack): it asks for the admin code again and is
//! refused while the show plays.

use crate::live::{lock, SharedHandle, Standard, MAX_CUE_NOTE, NOTE_PLAY_FROM_START};
use crate::model::{PanHome, Project};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 8787;
/// Code of the admin mode of a new project: six random digits (it can be changed in the Live tab).
pub fn new_code() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    format!("{:06}", h.finish() % 1_000_000)
}
const PAGE: &str = include_str!("web/index.html");
/// Bigger requests are refused (the page only sends small commands).
const MAX_BODY: u64 = 16 * 1024;
/// Biggest project file accepted by `/api/project`.
const MAX_PROJECT: u64 = 64 * 1024 * 1024;

/// How the changes made from the phone are kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SaveMode {
    /// Into the open project file (the usual save).
    Project,
    /// Into a copy next to it (the open project then is the copy).
    New,
    /// Not saved: valid until the program is closed.
    None,
}

/// Commands carried out by the window: they need the MIDI connection or change the project.
#[derive(Debug, Clone, PartialEq)]
pub enum WebCmd {
    MidiConnect(String),
    MidiDisconnect,
    MidiChannel(u8),
    RefreshPorts,
    DmxConnect(String),
    DmxDisconnect,
    /// Rack mode on the computer of LightSciò (see `DevicePorts::rack_mode`).
    RackMode(bool),
    CalibStart(Vec<u32>),
    CalibAnswer(PanHome),
    CalibCancel,
    Save { mode: SaveMode, name: String },
    /// Ask how to keep the changes (the "save" button of the page).
    SaveAsk,
    /// Edit a saved position: its heads light up where it points.
    PosOpen(u32),
    /// Move the heads `ids` (all the heads of the position if empty) of the position being
    /// edited, in degrees: `right` to the right seen from the audience, `back` towards the back.
    PosNudge { ids: Vec<u32>, right: f32, back: f32 },
    /// Put the position back as it was when opened.
    PosRevert,
    PosClose,
    /// Place fixtures on stage, all together (a group): (id, x, y, z) in meters, see `FixtureInstance`.
    FixtureMove(Vec<(u32, f32, f32, f32)>),
    /// Replace the open project with this one (sent from the page) and save it over the open file.
    ReplaceProject(Box<Project>),
}

#[derive(Default)]
pub struct WebState {
    /// What the window knows (MIDI, ports, lights, orientation…), refreshed a few times a second.
    pub snapshot: Value,
    /// Commands waiting for the window.
    pub cmds: Vec<WebCmd>,
    /// Devices seen recently: address → last request.
    pub clients: HashMap<std::net::IpAddr, Instant>,
}

impl WebState {
    /// Phones / tablets that asked something in the last seconds.
    pub fn clients_now(&self) -> usize {
        self.clients.values().filter(|t| t.elapsed() < Duration::from_secs(6)).count()
    }
}

pub type WebHandle = Arc<Mutex<WebState>>;

pub fn web_lock(web: &WebHandle) -> std::sync::MutexGuard<'_, WebState> {
    web.lock().unwrap_or_else(|e| e.into_inner())
}

/// The running server; stopped when dropped.
pub struct WebServer {
    server: Option<Arc<tiny_http::Server>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// The port it listens on.
    pub port: u16,
    /// The port asked for: another one when that was taken or reserved (see `start`).
    pub requested: u16,
}

/// How many ports after the one asked for are tried. Windows with Hyper-V / WSL / Docker
/// reserves blocks of 100 ports that change at every start (e.g. 8749–8848): past the block.
const PORT_TRIES: u16 = 250;

impl WebServer {
    /// Listen on every network interface on `port` (0 = any free port, for the tests); if it
    /// cannot be used (taken, or reserved by the system), on the first free one after it.
    pub fn start(port: u16, shared: SharedHandle, web: WebHandle, ctx: egui::Context) -> Result<WebServer, String> {
        let requested = port;
        let first = tiny_http::Server::http(("0.0.0.0", port)).map_err(|e| e.to_string());
        let server = match first {
            Ok(s) => s,
            Err(e) if port == 0 => return Err(e),
            Err(e) => (1..=PORT_TRIES)
                .filter_map(|i| port.checked_add(i))
                .find_map(|p| tiny_http::Server::http(("0.0.0.0", p)).ok())
                .ok_or(e)?,
        };
        let server = Arc::new(server);
        let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(port);
        let s = server.clone();
        let thread = std::thread::Builder::new()
            .name("web".into())
            .spawn(move || {
                for req in s.incoming_requests() {
                    handle(req, &shared, &web, &ctx);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(WebServer { server: Some(server), thread: Some(thread), port, requested })
    }
}

impl Drop for WebServer {
    fn drop(&mut self) {
        if let Some(s) = self.server.take() {
            s.unblock();
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            drop(s);
            // tiny_http wakes its listening thread by connecting to 0.0.0.0, which Windows
            // refuses: wake it on the loopback, so that it closes the port
            let _ = std::net::TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_millis(300));
        }
    }
}

/// The address of this computer on the local network (the interface of the default route):
/// what to type on the phone. Nothing is sent.
pub fn local_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:1").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

fn header(k: &str, v: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header")
}

fn respond(req: tiny_http::Request, code: u16, kind: &str, body: String) {
    let resp = tiny_http::Response::from_string(body)
        .with_status_code(code)
        .with_header(header("Content-Type", kind))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(resp);
}

fn handle(mut req: tiny_http::Request, shared: &SharedHandle, web: &WebHandle, ctx: &egui::Context) {
    if let Some(a) = req.remote_addr() {
        web_lock(web).clients.insert(a.ip(), Instant::now());
    }
    let url = req.url().split('?').next().unwrap_or("").to_string();
    match (req.method(), url.as_str()) {
        (tiny_http::Method::Get, "/" | "/index.html") => respond(req, 200, "text/html; charset=utf-8", PAGE.to_string()),
        (tiny_http::Method::Get, "/api/state") => {
            let body = state(shared, web).to_string();
            respond(req, 200, "application/json", body)
        }
        (tiny_http::Method::Post, "/api/cmd") => {
            if req.body_length().unwrap_or(0) as u64 > MAX_BODY {
                return respond(req, 413, "application/json", json!({"error": "too big"}).to_string());
            }
            let mut body = String::new();
            use std::io::Read;
            let read = req.as_reader().take(MAX_BODY).read_to_string(&mut body);
            let result = read.map_err(|e| e.to_string()).and_then(|_| serde_json::from_str::<Value>(&body).map_err(|e| e.to_string())).and_then(|v| command(&v, shared, web));
            ctx.request_repaint();
            match result {
                Ok(()) => respond(req, 200, "application/json", json!({"ok": true}).to_string()),
                Err(e) => respond(req, 400, "application/json", json!({"error": e}).to_string()),
            }
        }
        (tiny_http::Method::Post, "/api/project") => {
            let result = replace_project(&mut req, shared, web);
            ctx.request_repaint();
            match result {
                Ok(()) => respond(req, 200, "application/json", json!({"ok": true}).to_string()),
                Err((code, e)) => respond(req, code, "application/json", json!({"error": e}).to_string()),
            }
        }
        _ => respond(req, 404, "text/plain", "not found".into()),
    }
}

/// The code of the admin mode, if the project has one.
fn check_code(shared: &SharedHandle, code: &str) -> Result<(), String> {
    let s = lock(shared);
    let want = s.project.settings.web_code.trim();
    if !want.is_empty() && code.trim() != want {
        return Err(crate::i18n::ts("Codice errato").into());
    }
    Ok(())
}

/// A project file sent by the page (header `X-Admin-Code`): checked here, opened by the window.
fn replace_project(req: &mut tiny_http::Request, shared: &SharedHandle, web: &WebHandle) -> Result<(), (u16, String)> {
    let code = req.headers().iter().find(|h| h.field.equiv("X-Admin-Code")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
    check_code(shared, &code).map_err(|e| (403, e))?;
    if lock(shared).transport.playing {
        return Err((409, crate::i18n::ts("Ferma lo show prima di sostituire il progetto").into()));
    }
    let too_big = || (413, crate::i18n::ts("File troppo grande").to_string());
    if req.body_length().unwrap_or(0) as u64 > MAX_PROJECT {
        return Err(too_big());
    }
    let mut body = String::new();
    use std::io::Read;
    req.as_reader().take(MAX_PROJECT + 1).read_to_string(&mut body).map_err(|e| (400, e.to_string()))?;
    if body.len() as u64 > MAX_PROJECT {
        return Err(too_big());
    }
    let p = crate::files::parse_project(&body).map_err(|e| (400, e))?;
    web_lock(web).cmds.push(WebCmd::ReplaceProject(Box::new(p)));
    Ok(())
}

/// What the page shows: the snapshot of the window plus the live part read now.
pub fn state(shared: &SharedHandle, web: &WebHandle) -> Value {
    let mut v = web_lock(web).snapshot.clone();
    if !v.is_object() {
        v = json!({});
    }
    let s = lock(shared);
    let tr = &s.transport;
    let pos = tr.pos();
    let song = s.project.songs.get(tr.song);
    let (scene, section) = match song {
        Some(song) => {
            let ci = song.cues.partition_point(|c| c.time <= pos);
            let scene = if ci > 0 { Some(json!({"n": ci - 1, "name": song.cues[ci - 1].name})) } else { None };
            (scene, song.section_at(pos).map(|i| song.sections[i].label.clone()))
        }
        None => (None, None),
    };
    v["live"] = json!({
        "playing": tr.playing,
        "song": tr.song,
        "song_name": song.map(|x| x.name.clone()),
        "pos": pos,
        "scene": scene,
        "section": section,
        "by_midi": tr.by_midi,
        "midi_age": s.last_midi.map(|t| t.elapsed().as_secs_f32()),
        "blackout": s.blackout,
        "front": s.front,
        "front_count": s.project.fixtures.iter().filter(|f| s.project.group_kind(f.group) == crate::model::GroupKind::FrontWash).count(),
        "standard": match s.standard {
            Some(Standard::Fast) => json!("fast"),
            Some(Standard::Slow) => json!("slow"),
            None => Value::Null,
        },
        "dmx_on": s.dmx.port.is_some(),
        "dmx_ok": s.dmx_status.starts_with("Collegato"),
        "dmx_status": crate::i18n::t(&s.dmx_status),
        "dmx_port": s.dmx.port,
    });
    v
}

fn get_u32(v: &Value, k: &str) -> Result<u32, String> {
    v.get(k).and_then(|x| x.as_u64()).map(|x| x as u32).ok_or_else(|| format!("{k} missing"))
}

fn get_f32(v: &Value, k: &str) -> Result<f32, String> {
    v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite()).ok_or_else(|| format!("{k} missing"))
}

fn get_ids(v: &Value) -> Vec<u32> {
    v.get("ids").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default()
}

fn get_str(v: &Value, k: &str) -> Result<String, String> {
    v.get(k).and_then(|x| x.as_str()).map(str::to_string).ok_or_else(|| format!("{k} missing"))
}

/// A command for the window, from the JSON the page sends.
pub fn parse_cmd(v: &Value) -> Result<WebCmd, String> {
    let c = get_str(v, "cmd")?;
    Ok(match c.as_str() {
        "midi_connect" => WebCmd::MidiConnect(get_str(v, "port")?),
        "midi_disconnect" => WebCmd::MidiDisconnect,
        "midi_channel" => WebCmd::MidiChannel(get_u32(v, "channel")?.min(16) as u8),
        "refresh_ports" => WebCmd::RefreshPorts,
        "dmx_connect" => WebCmd::DmxConnect(get_str(v, "port")?),
        "dmx_disconnect" => WebCmd::DmxDisconnect,
        "rack_mode" => WebCmd::RackMode(v.get("on").and_then(|x| x.as_bool()).ok_or("on missing")?),
        "calib_start" => WebCmd::CalibStart(get_ids(v)),
        "calib_answer" => WebCmd::CalibAnswer(serde_json::from_value(v.get("dir").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())?),
        "calib_cancel" => WebCmd::CalibCancel,
        "save" => WebCmd::Save {
            mode: match get_str(v, "mode")?.as_str() {
                "project" => SaveMode::Project,
                "new" => SaveMode::New,
                "none" => SaveMode::None,
                m => return Err(format!("save mode {m}")),
            },
            name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        },
        "save_ask" => WebCmd::SaveAsk,
        "pos_open" => WebCmd::PosOpen(get_u32(v, "id")?),
        // a few degrees at a time
        "pos_nudge" => WebCmd::PosNudge { ids: get_ids(v), right: get_f32(v, "right")?.clamp(-20.0, 20.0), back: get_f32(v, "back")?.clamp(-20.0, 20.0) },
        "pos_revert" => WebCmd::PosRevert,
        "pos_close" => WebCmd::PosClose,
        "fixture_move" => WebCmd::FixtureMove(
            v.get("moves")
                .and_then(|x| x.as_array())
                .ok_or("moves missing")?
                .iter()
                .map(|m| Ok((get_u32(m, "id")?, get_f32(m, "x")?, get_f32(m, "y")?, get_f32(m, "z")?)))
                .collect::<Result<Vec<_>, String>>()?,
        ),
        other => return Err(format!("unknown command {other}")),
    })
}

/// Carry out a command of the page: the live ones here, the others queued for the window.
fn command(v: &Value, shared: &SharedHandle, web: &WebHandle) -> Result<(), String> {
    let c = get_str(v, "cmd")?;
    let now = Instant::now();
    match c.as_str() {
        "admin" => check_code(shared, &get_str(v, "code")?)?,
        "blackout" => lock(shared).blackout = v.get("on").and_then(|x| x.as_bool()).unwrap_or(false),
        // front lights on to talk between the songs: the blackout ends (both fade)
        "front" => {
            let on = v.get("on").and_then(|x| x.as_bool()).unwrap_or(false);
            let mut s = lock(shared);
            s.front = on;
            if on {
                s.blackout = false;
            }
        }
        // a standard scene over the show (null: off), e.g. a song that ends differently
        "standard" => {
            let which = match v.get("which").and_then(|x| x.as_str()) {
                Some("fast") => Some(Standard::Fast),
                Some("slow") => Some(Standard::Slow),
                None => None,
                Some(o) => return Err(format!("standard {o}")),
            };
            lock(shared).set_standard(which);
        }
        "identify" => {
            let id = get_u32(v, "id")?;
            lock(shared).identify = Some((vec![id], now));
        }
        // test without player: the same MIDI messages the player would send
        "test_song" | "test_start" | "test_scene" | "test_stop" => {
            let mut s = lock(shared);
            let ch = s.project.settings.midi_channel.clamp(1, 16) - 1;
            if c == "test_stop" {
                s.stop_show();
                return Ok(());
            }
            let si = get_u32(v, "song")? as usize;
            let prog = s.project.songs.get(si).map(|x| x.program).ok_or("song missing")?;
            s.handle_midi(&[0xC0 | ch, prog], now);
            match c.as_str() {
                "test_start" => s.handle_midi(&[0x90 | ch, NOTE_PLAY_FROM_START, 100], now),
                "test_scene" => {
                    let n = get_u32(v, "scene")?;
                    if n > MAX_CUE_NOTE as u32 {
                        return Err("scene out of range".into());
                    }
                    // the scene itself, whatever the notes of the files say
                    s.start_scene(n as usize, now);
                }
                _ => {}
            }
        }
        _ => {
            let cmd = parse_cmd(v)?;
            web_lock(web).cmds.push(cmd);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use std::io::{Read, Write};

    fn http(port: u16, req: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn post(port: u16, body: &str) -> String {
        http(port, &format!("POST /api/cmd HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()))
    }

    #[test]
    fn the_page_shows_the_live_and_sends_commands() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let mut song = Song::new("Brano", 3);
        song.cues.push(Cue::blank(0.0, "Intro"));
        song.cues.push(Cue::blank(10.0, "Ritornello"));
        p.songs.push(song);
        p.settings.midi_channel = 16;
        let shared = crate::live::Shared::new(p);
        let web: WebHandle = Default::default();
        web_lock(&web).snapshot = json!({"project": "Prova"});
        let server = WebServer::start(0, shared.clone(), web.clone(), egui::Context::default()).unwrap();
        let port = server.port;
        // the page
        let page = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("<html"), "{}", &page[..page.len().min(200)]);
        // live commands act on the output at once
        assert!(post(port, r#"{"cmd":"blackout","on":true}"#).contains("200 OK"));
        assert!(lock(&shared).blackout);
        post(port, r#"{"cmd":"front","on":true}"#);
        assert!(lock(&shared).front && !lock(&shared).blackout, "the front lights end the blackout");
        post(port, r#"{"cmd":"front","on":false}"#);
        assert!(!lock(&shared).front);
        // the standard scenes: one at a time, they end the blackout
        post(port, r#"{"cmd":"blackout","on":true}"#);
        post(port, r#"{"cmd":"standard","which":"fast"}"#);
        assert_eq!(lock(&shared).standard, Some(Standard::Fast));
        assert!(!lock(&shared).blackout);
        post(port, r#"{"cmd":"standard","which":"slow"}"#);
        assert_eq!(lock(&shared).standard, Some(Standard::Slow));
        let st = http(port, "GET /api/state HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        assert!(st.contains(r#""standard":"slow""#), "{st}");
        post(port, r#"{"cmd":"standard","which":null}"#);
        assert_eq!(lock(&shared).standard, None);
        assert!(post(port, r#"{"cmd":"standard","which":"medium"}"#).starts_with("HTTP/1.1 400"));
        // the master intensity is not changed from the page
        assert!(post(port, r#"{"cmd":"master","value":0.5}"#).starts_with("HTTP/1.1 400"));
        // a song that starts from its beginning ends the standard scene
        post(port, r#"{"cmd":"standard","which":"fast"}"#);
        post(port, r#"{"cmd":"test_start","song":0}"#);
        lock(&shared).out_levels();
        assert_eq!(lock(&shared).standard, None);
        post(port, r#"{"cmd":"test_stop"}"#);
        lock(&shared).out_levels();
        // test without player: scene 1 of the song = the time of that scene, playing
        post(port, r#"{"cmd":"test_scene","song":0,"scene":1}"#);
        {
            let s = lock(&shared);
            assert!(s.transport.playing && (s.transport.pos() - 10.0).abs() < 0.5, "pos {}", s.transport.pos());
        }
        // the state: the snapshot of the window plus the live part
        let st = http(port, "GET /api/state HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        let body = st.split("\r\n\r\n").nth(1).unwrap();
        let v: Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["project"], "Prova");
        assert_eq!(v["live"]["scene"]["name"], "Ritornello");
        assert_eq!(v["live"]["blackout"], false, "a scene note ends the blackout");
        assert_eq!(v["live"]["standard"], Value::Null);
        // window commands are queued
        post(port, r#"{"cmd":"calib_answer","dir":"Right"}"#);
        post(port, r#"{"cmd":"save","mode":"new","name":"Tour"}"#);
        assert_eq!(web_lock(&web).cmds, vec![WebCmd::CalibAnswer(PanHome::Right), WebCmd::Save { mode: SaveMode::New, name: "Tour".into() }]);
        // positions and fixtures from the stage tab
        web_lock(&web).cmds.clear();
        post(port, r#"{"cmd":"pos_open","id":3}"#);
        post(port, r#"{"cmd":"pos_nudge","ids":[],"right":-1,"back":99}"#);
        post(port, r#"{"cmd":"fixture_move","moves":[{"id":2,"x":1.5,"y":3,"z":4.25},{"id":3,"x":-1,"y":3,"z":4.25}]}"#);
        post(port, r#"{"cmd":"save_ask"}"#);
        assert_eq!(
            web_lock(&web).cmds,
            vec![
                WebCmd::PosOpen(3),
                WebCmd::PosNudge { ids: vec![], right: -1.0, back: 20.0 },
                WebCmd::FixtureMove(vec![(2, 1.5, 3.0, 4.25), (3, -1.0, 3.0, 4.25)]),
                WebCmd::SaveAsk
            ]
        );
        assert!(post(port, r#"{"cmd":"fixture_move","moves":[{"id":2,"x":1}]}"#).starts_with("HTTP/1.1 400"));
        // the admin mode asks for the code of the project
        let code = lock(&shared).project.settings.web_code.clone();
        assert!(code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()), "{code}");
        assert!(post(port, &format!(r#"{{"cmd":"admin","code":"{code}"}}"#)).contains("200 OK"));
        let wrong = if code == "111111" { "222222" } else { "111111" };
        assert!(post(port, &format!(r#"{{"cmd":"admin","code":"{wrong}"}}"#)).starts_with("HTTP/1.1 400"));
        // a new project file: with the code, and not while the show plays
        web_lock(&web).cmds.clear();
        let other = Project { name: "Aggiornato".into(), ..Project::default() };
        let file = serde_json::to_string(&other).unwrap();
        let upload = |code: &str| {
            http(port, &format!("POST /api/project HTTP/1.1\r\nHost: x\r\nX-Admin-Code: {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{file}", file.len()))
        };
        assert!(upload(wrong).starts_with("HTTP/1.1 403"));
        assert!(upload(&code).starts_with("HTTP/1.1 409"), "the show is playing");
        post(port, r#"{"cmd":"test_stop"}"#);
        assert!(upload(&code).contains("200 OK"));
        assert!(matches!(&web_lock(&web).cmds[..], [WebCmd::ReplaceProject(p)] if p.name == "Aggiornato"));
        let bad = "{not a project";
        assert!(http(port, &format!("POST /api/project HTTP/1.1\r\nHost: x\r\nX-Admin-Code: {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad}", bad.len())).starts_with("HTTP/1.1 400"));
        // nonsense is refused
        assert!(post(port, r#"{"cmd":"format_disk"}"#).starts_with("HTTP/1.1 400"));
        assert!(post(port, "not json").starts_with("HTTP/1.1 400"));
        assert_eq!(web_lock(&web).clients_now(), 1);
        // the port taken: the next free one
        let next = WebServer::start(port, shared.clone(), web.clone(), egui::Context::default()).unwrap();
        assert!(next.port > port && next.requested == port, "{} {}", next.port, next.requested);
        drop(next);
        drop(server);
        // the port is free again soon (the server can be switched on again)
        let free = (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
        });
        assert!(free, "stopped");
    }
}
