//! State shared between the window, the MIDI listener and the DMX thread.

use crate::model::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// MIDI note numbers with a fixed meaning.
pub const NOTE_PLAY_FROM_START: u8 = 120;
pub const NOTE_STOP: u8 = 121;
pub const NOTE_BLACKOUT: u8 = 122;
pub const MAX_CUE_NOTE: u8 = 119;

/// Sync by time (`MidiSync::Time`): the files have a marker every this many seconds.
pub const MARKER_EVERY: f64 = 2.0;
/// A marker is a note 0..=119 with a velocity from 100 up: marker k = note k % 120 with
/// velocity 100 + k / 120 (the first 4 minutes at velocity 100, like the other notes).
const MARKER_VELOCITY: u8 = 100;
/// Markers that fit in the velocities: 28 × 120, almost 2 hours.
pub const MAX_MARKERS: u32 = (128 - MARKER_VELOCITY as u32) * (MAX_CUE_NOTE as u32 + 1);
/// A transport this close to a marker is only realigned (not counted as a change).
const MARKER_DRIFT: f64 = 0.25;

/// (note, velocity) of marker `k` (at `k * MARKER_EVERY` seconds).
pub fn marker_note(k: u32) -> Option<(u8, u8)> {
    let per = MAX_CUE_NOTE as u32 + 1;
    (k < MAX_MARKERS).then(|| ((k % per) as u8, MARKER_VELOCITY + (k / per) as u8))
}

/// The marker of a note 0..=119 and its velocity (a lower velocity: the first 120 markers).
pub fn marker_index(note: u8, velocity: u8) -> u32 {
    velocity.saturating_sub(MARKER_VELOCITY) as u32 * (MAX_CUE_NOTE as u32 + 1) + note as u32
}

/// Moving heads at a saved position being edited: (fixture id, pan, tilt) each, and whether they are lit.
pub type AimPreview = (Vec<(u32, f32, f32)>, bool);

#[derive(Clone, Debug)]
pub struct Transport {
    pub song: usize,
    pub playing: bool,
    pub anchor: Instant,
    pub anchor_pos: f64,
    /// Incremented on every change, so the window can react.
    pub gen: u64,
    pub by_midi: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Transport { song: 0, playing: false, anchor: Instant::now(), anchor_pos: 0.0, gen: 0, by_midi: false }
    }
}

impl Transport {
    pub fn pos(&self) -> f64 {
        if self.playing {
            self.anchor_pos + self.anchor.elapsed().as_secs_f64()
        } else {
            self.anchor_pos
        }
    }
    pub fn play_from(&mut self, pos: f64, at: Instant, by_midi: bool) {
        self.playing = true;
        self.anchor = at;
        self.anchor_pos = pos.max(0.0);
        self.by_midi = by_midi;
        self.gen += 1;
    }
    pub fn pause(&mut self) {
        self.anchor_pos = self.pos();
        self.playing = false;
        self.gen += 1;
    }
    pub fn stop(&mut self, by_midi: bool) {
        self.playing = false;
        self.anchor_pos = 0.0;
        self.by_midi = by_midi;
        self.gen += 1;
    }
    pub fn seek(&mut self, pos: f64) {
        self.anchor_pos = pos.max(0.0);
        self.anchor = Instant::now();
        self.gen += 1;
    }
    /// Re-align to an external clock (audio player) without counting as a change.
    pub fn realign(&mut self, pos: f64) {
        if self.playing {
            self.anchor = Instant::now();
            self.anchor_pos = pos;
        }
    }
}

/// What the fixture lab sends: the values of one fixture from its DMX address, over
/// everything else (and the other fixtures dark if `solo`).
#[derive(Clone, Debug, PartialEq)]
pub struct LabOut {
    pub address: u16,
    pub values: Vec<u8>,
    pub solo: bool,
}

pub struct DmxConfig {
    pub port: Option<String>,
    pub fps: u32,
}

/// Seconds the blackout and the front lights take to come and go.
pub const OUT_FADE: f32 = 0.5;
/// Seconds a standard scene takes to come over the show and to go.
pub const STANDARD_FADE: f32 = 1.0;

/// The standard scenes of the web app: one for any song, lit over the show when the show
/// goes wrong (a song that ends differently from the backing track…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    Fast,
    Slow,
}

pub struct Shared {
    pub project: Arc<Project>,
    pub transport: Transport,
    pub blackout: bool,
    /// The front lights (group "Wash frontale") in white over the show: to light the singer
    /// while talking between the songs.
    pub front: bool,
    /// How far the blackout and the front lights are (0..1 each), and when that was: they
    /// follow `blackout` and `front` in `OUT_FADE` seconds.
    pub fade: (f32, f32, Instant),
    /// The standard scene asked.
    pub standard: Option<Standard>,
    /// When the standard scene was last switched on: its effects and movements start there.
    pub standard_since: Instant,
    /// The standard scene shown and how far it is (0..1): it follows `standard` in
    /// `STANDARD_FADE` seconds (from one to the other: the first goes, then the second comes).
    pub standard_out: (Standard, f32, Instant),
    /// Playing, and which song, at the last look (see `out_levels`).
    pub play_seen: (bool, usize),
    pub identify: Option<(Vec<u32>, Instant)>,
    pub universe: [u8; 512],
    pub dmx: DmxConfig,
    pub dmx_status: String,
    pub dmx_frames: u64,
    pub midi_log: VecDeque<String>,
    pub midi_clock_count: u64,
    pub last_midi: Option<Instant>,
    /// Manual channel overrides from the test panel (channel index, value).
    pub test_channels: Option<Vec<(usize, u8)>>,
    /// Channels set by hand in the "Canali" panel (override the show).
    pub manual: crate::engine::Manual,
    /// Moving heads shown at a saved position being edited: (fixture id, pan, tilt), lit.
    pub aim_preview: Option<AimPreview>,
    /// Master intensity received by MIDI CC7, picked up by the window.
    pub pending_master: Option<f32>,
    /// Master intensity used by the output (the project value, or the last CC7).
    pub master: f32,
    /// The fixture lab is open: it drives one fixture by itself.
    pub lab: Option<LabOut>,
}

pub type SharedHandle = Arc<Mutex<Shared>>;

impl Shared {
    pub fn new(project: Project) -> SharedHandle {
        let fps = project.settings.dmx_fps;
        let master = project.settings.master;
        Arc::new(Mutex::new(Shared {
            project: Arc::new(project),
            transport: Transport::default(),
            blackout: false,
            front: false,
            fade: (0.0, 0.0, Instant::now()),
            standard: None,
            standard_since: Instant::now(),
            standard_out: (Standard::Fast, 0.0, Instant::now()),
            play_seen: (false, 0),
            identify: None,
            universe: [0; 512],
            dmx: DmxConfig { port: None, fps },
            dmx_status: "Uscita DMX non collegata".into(),
            dmx_frames: 0,
            midi_log: VecDeque::new(),
            midi_clock_count: 0,
            last_midi: None,
            test_channels: None,
            manual: Default::default(),
            aim_preview: None,
            pending_master: None,
            master,
            lab: None,
        }))
    }
    /// Blackout and front lights now (0..1 each), moving towards what is asked; the
    /// standard scene too (`standard_out`).
    /// A song that starts playing ends the blackout and the standard scene (by MIDI, from the
    /// computer, from the test of the web app); the same song going on after a pause leaves them.
    pub fn out_levels(&mut self) -> (f32, f32) {
        let seen = (self.transport.playing, self.transport.song);
        if seen.0 && (!self.play_seen.0 || seen.1 != self.play_seen.1) {
            let resumed = seen.1 == self.play_seen.1 && self.transport.pos() > 1.0;
            if !resumed && self.blackout {
                self.blackout = false;
                self.log("Inizia un brano → blackout OFF".into());
            }
            if !resumed && self.standard.is_some() {
                self.standard = None;
                self.log("Inizia un brano → scena standard OFF".into());
            }
        }
        let (kind, level, at) = self.standard_out;
        let now = Instant::now();
        let step = now.saturating_duration_since(at).as_secs_f32() / STANDARD_FADE;
        self.standard_out = match self.standard {
            Some(want) if want == kind => (want, (level + step).min(1.0), now),
            // the other one is gone: this one comes, from the start of its movements
            Some(want) if level <= 0.0 => {
                self.standard_since = now;
                (want, step.min(1.0), now)
            }
            _ => (kind, (level - step).max(0.0), now),
        };
        self.play_seen = seen;
        let now = Instant::now();
        let step = now.saturating_duration_since(self.fade.2).as_secs_f32() / OUT_FADE;
        let go = |v: f32, on: bool| if on { (v + step).min(1.0) } else { (v - step).max(0.0) };
        self.fade = (go(self.fade.0, self.blackout), go(self.fade.1, self.front), now);
        (self.fade.0, self.fade.1)
    }

    /// Sync by time, playing, and the show of the song not over: the player that stops (at the
    /// end of its track, or by hand) does not stop the lights. They go on by themselves to
    /// the last scene; the next song (Program Change) or the stop of the computer or of the
    /// phone stop them.
    fn goes_on(&self) -> bool {
        let song = self.project.songs.get(self.transport.song);
        self.project.settings.midi_sync == MidiSync::Time && self.transport.playing && song.is_some_and(|s| self.transport.pos() < s.show_content_end())
    }

    /// Stop the show (the stop button of the web app's test): always, whatever the sync.
    pub fn stop_show(&mut self) {
        self.transport.stop(true);
        self.log("Stop".into());
    }

    /// Play the current song from the start of scene `n` (a scene note, or the test without player).
    pub fn start_scene(&mut self, n: usize, at: Instant) {
        let Some(song) = self.project.songs.get(self.transport.song) else { return };
        if let Some(c) = song.cues.get(n) {
            let (t, name) = (c.time, c.name.clone());
            self.blackout = false;
            self.transport.play_from(t, at, true);
            self.log(format!("Nota {n} → scena «{name}» ({:.2}s)", t));
        } else {
            self.log(format!("Nota {n}: il brano non ha una scena {}", n));
        }
    }

    /// A time marker: the song is at `k * MARKER_EVERY` seconds. Close to it: only realigned,
    /// quietly (one every two seconds); otherwise the show jumps there (and plays).
    fn marker(&mut self, k: u32, at: Instant) {
        let pos = k as f64 * MARKER_EVERY;
        let tr = &mut self.transport;
        if tr.playing && (tr.pos() - pos).abs() < MARKER_DRIFT {
            tr.anchor = at;
            tr.anchor_pos = pos;
            return;
        }
        tr.play_from(pos, at, true);
        self.log(format!("Marcatore {k} → {:.0}s", pos));
    }

    /// Switch a standard scene on (it ends the blackout: it is there to light the stage) or off.
    pub fn set_standard(&mut self, standard: Option<Standard>) {
        if standard.is_some() && standard != self.standard {
            self.blackout = false;
            // a scene that comes from dark starts its movements (another one still fading out
            // keeps its own: the new one restarts them when it comes, see `out_levels`)
            if self.standard_out.1 <= 0.0 {
                self.standard_since = Instant::now();
            }
        }
        self.standard = standard;
    }

    /// The standard scene now, if one is shown: (which, how far 0..1, seconds since it started).
    pub fn standard_now(&self) -> Option<(Standard, f32, f64)> {
        let (kind, level, _) = self.standard_out;
        (level > 0.0).then(|| (kind, level, self.standard_since.elapsed().as_secs_f64()))
    }

    pub fn log(&mut self, s: String) {
        let ts = chrono_like();
        self.midi_log.push_front(format!("{ts}  {s}"));
        while self.midi_log.len() > 200 {
            self.midi_log.pop_back();
        }
    }

    /// React to one incoming MIDI message.
    pub fn handle_midi(&mut self, msg: &[u8], at: Instant) {
        if msg.is_empty() {
            return;
        }
        let status = msg[0];
        if status != 0xF8 && status != 0xFE {
            self.last_midi = Some(at);
        }
        match status {
            0xF8 => {
                self.midi_clock_count += 1;
                return;
            }
            0xFA => {
                self.transport.play_from(0.0, at, true);
                self.log("MIDI Start → show dall'inizio".into());
                return;
            }
            0xFB => {
                let p = self.transport.pos();
                self.transport.play_from(p, at, true);
                self.log("MIDI Continue → riprende".into());
                return;
            }
            0xFC => {
                if self.goes_on() {
                    self.log("MIDI Stop: lo show continua fino all'ultima scena".into());
                    return;
                }
                self.transport.pause();
                self.transport.by_midi = true;
                self.log("MIDI Stop → pausa".into());
                return;
            }
            0xF2 if msg.len() >= 3 => {
                let sixteenths = msg[1] as u32 | ((msg[2] as u32) << 7);
                let song = self.project.songs.get(self.transport.song);
                let spb = song.and_then(|s| s.analysis.as_ref()).map(|a| a.spb()).unwrap_or(0.5);
                let pos = sixteenths as f64 * spb / 4.0;
                self.transport.seek(pos);
                self.log(format!("Song Position → {:.2}s", pos));
                return;
            }
            0xF0..=0xFF => return,
            _ => {}
        }
        let kind = status & 0xF0;
        let chan = (status & 0x0F) + 1;
        let want = self.project.settings.midi_channel;
        if want != 0 && chan != want {
            self.log(format!("Ignorato (canale {chan}, ascolto il {want})"));
            return;
        }
        match kind {
            0xC0 if msg.len() >= 2 => {
                let prog = msg[1];
                if let Some(i) = self.project.songs.iter().position(|s| s.program == prog) {
                    self.transport.song = i;
                    self.transport.stop(true);
                    let name = self.project.songs[i].name.clone();
                    self.log(format!("Program Change {prog} → brano «{name}»"));
                } else {
                    self.log(format!("Program Change {prog}: nessun brano con questo numero"));
                }
            }
            0x90 if msg.len() >= 3 && msg[2] > 0 => {
                let note = msg[1];
                if note == NOTE_BLACKOUT {
                    self.blackout = !self.blackout;
                    self.log(format!("Nota {note} → blackout {}", if self.blackout { "ON" } else { "OFF" }));
                    return;
                }
                let si = self.transport.song;
                let Some(song) = self.project.songs.get(si) else {
                    self.log(format!("Nota {note}: nessun brano selezionato"));
                    return;
                };
                match note {
                    NOTE_PLAY_FROM_START => {
                        self.blackout = false;
                        self.transport.play_from(0.0, at, true);
                        self.log(format!("Nota {note} → «{}» dall'inizio", song.name));
                    }
                    NOTE_STOP if self.goes_on() => self.log(format!("Nota {note} (stop): lo show continua fino all'ultima scena")),
                    NOTE_STOP => {
                        self.transport.stop(true);
                        self.log(format!("Nota {note} → stop"));
                    }
                    NOTE_BLACKOUT => {}
                    n if n <= MAX_CUE_NOTE => match self.project.settings.midi_sync {
                        MidiSync::Scenes => self.start_scene(n as usize, at),
                        MidiSync::Time => self.marker(marker_index(n, msg[2]), at),
                    },
                    _ => self.log(format!("Nota {note}: non usata")),
                }
            }
            0x90 | 0x80 => {}
            0xB0 if msg.len() >= 3 => {
                // CC 7 = master intensity (handy from a pedal / controller)
                if msg[1] == 7 {
                    let m = msg[2] as f32 / 127.0;
                    self.master = m;
                    self.pending_master = Some(m);
                    self.log(format!("CC7 → master {}%", (msg[2] as u32 * 100) / 127));
                }
            }
            _ => self.log(format!("Messaggio MIDI {:02X?}", msg)),
        }
    }
}

fn chrono_like() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let s = (now / 1000) % 86400;
    format!("{:02}:{:02}:{:02}.{:03}", s / 3600, (s / 60) % 60, s % 60, now % 1000)
}

/// Lock the shared state even if another thread panicked while holding it:
/// the DMX output and the MIDI input must keep working during a show.
pub fn lock(shared: &SharedHandle) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}
