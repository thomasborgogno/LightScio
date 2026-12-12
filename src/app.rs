//! The application: its state (`App`), the frame loop, the transport and the undo stack.
//! Project files are in `files.rs`, background work in `jobs.rs`, the screens in `ui/`.

use crate::audio::Player;
use crate::dmx::{self, PortInfo};
use crate::engine::{self, FxState};
use crate::files::{demo_project, load_project};
use crate::i18n::ts;
use crate::jobs::Job;
use crate::live::{Shared, SharedHandle};
use crate::midi::MidiIn;
use crate::model::*;
use crate::ui::prefs::{apply_prefs, setup_style, Prefs};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Rig,
    Songs,
    Show,
    Live,
}

/// What the File menu does to the whole project (asks first when there are unsaved changes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    New,
    Open,
    Demo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sel {
    None,
    Section(usize),
    Cue(usize),
    Hit(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub enum TlDrag {
    Cue(usize),
    Hit(usize),
    /// The end of a hit: its length.
    HitEnd(usize),
    /// The start of a hit, its end staying where it is.
    HitStart(usize),
    Boundary(usize),
    Seek,
    /// Lane being resized: lane, pointer y at start, height at start, lanes of that kind above.
    Resize(crate::ui::lanes::Lane, f32, f32, usize),
}

pub struct Timeline {
    pub pps: f32,
    pub start: f64,
    pub follow: bool,
    pub snap: bool,
    pub add_hit: HitKind,
    pub drag: Option<TlDrag>,
    /// Hits can be added / moved / deleted only in this mode.
    pub hit_mode: bool,
    /// Offset between the pointer and the start of the dragged item.
    pub grab: f64,
    /// Shift+click: the selection goes on from the selected part / scene (the first) to this
    /// one (index of the same kind). Valid only while the first one is still selected.
    pub range: Option<(Sel, usize)>,
    /// A copy following the mouse, to be put down with a click (see `ui::clipboard`).
    pub place: Option<crate::ui::clipboard::Placement>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StageMode {
    Patch,
    Perspective,
    Plan,
}

pub struct Shot {
    pub path: PathBuf,
    pub requested: bool,
}

pub struct App {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub catalog: Vec<FixtureDef>,
    pub tab: Tab,
    pub song: usize,
    pub sel: Sel,
    pub sel_fixture: Option<u32>,
    pub shared: SharedHandle,
    pub player: Player,
    pub audio_for: Option<usize>,
    pub midi: MidiIn,
    pub midi_ports: Vec<String>,
    pub midi_choice: String,
    pub dmx_ports: Vec<PortInfo>,
    pub dmx_choice: String,
    pub jobs: Vec<Job>,
    pub status: String,
    pub tl: Timeline,
    pub edit_def: Option<FixtureDef>,
    /// Fixture whose data sheet is open.
    pub info_def: Option<FixtureDef>,
    /// The fixture lab, when open.
    pub lab: Option<crate::lab::Lab>,
    /// Closing the lab with changes not exported: asked.
    pub lab_close_ask: bool,
    pub catalog_pick: String,
    pub add_count: u32,
    pub last_push: Instant,
    pub last_gen: u64,
    pub last_realign: Instant,
    pub screenshot: Option<Shot>,
    pub frame: u64,
    pub stage_mode: StageMode,
    pub undo: Vec<(usize, Song)>,
    pub show_all_groups: bool,
    /// The editor of the standard scenes is open: on the fast one (true) or the slow one.
    pub standard_edit: Option<bool>,
    /// A standard scene was lit from its editor to try it (switched off when it closes).
    pub standard_trying: bool,
    pub test_all: bool,
    pub states: Vec<FxState>,
    pub bpb_for_analysis: u32,
    /// Multi-selection of fixtures (always contains `sel_fixture` when set).
    pub sel_set: std::collections::BTreeSet<u32>,
    pub plan_drag: Option<crate::ui::stage::PlanDrag>,
    pub patch_drag: Option<crate::ui::patch::PatchDrag>,
    /// Favourite fixture models (kept across projects).
    pub favorites: Vec<FixtureDef>,
    /// Open Fixture Library: index, installed version, background job.
    pub ofl: Vec<crate::ofl::OflEntry>,
    pub ofl_info: Option<crate::ofl::LibInfo>,
    pub ofl_rx: Option<Receiver<crate::ofl::Msg>>,
    /// What the background job is doing (Italian source text).
    pub ofl_busy: Option<&'static str>,
    pub ofl_error: Option<String>,
    pub ofl_progress: Arc<Mutex<f32>>,
    /// The last check was asked by the user (report "up to date" too).
    pub ofl_manual: bool,
    pub ofl_cache: std::collections::HashMap<PathBuf, Result<Vec<FixtureDef>, String>>,
    /// Picked library fixture and mode index.
    pub ofl_pick: Option<(PathBuf, usize)>,
    pub search: String,
    /// Stop the preview at this time (listening to one part).
    pub play_until: Option<f64>,
    /// The preview plays this stretch over and over (the selected parts / scenes).
    pub loop_range: Option<(f64, f64)>,
    /// Play request waiting for the audio to be loaded: (from, until).
    pub pending_play: Option<(f64, Option<f64>)>,
    /// Song whose audio was already loaded automatically once (avoid retry loops).
    pub auto_audio_tried: Option<usize>,
    /// Waveform peaks per song (not saved; rebuilt when the audio is loaded).
    pub waves: std::collections::HashMap<usize, Vec<Vec<f32>>>,
    /// Analysis editor (Brani e analisi tab).
    pub ed: EditorState,
    /// Last grid sent to the metronome.
    pub metro_key: String,
    /// "Convert show for other lights" dialog.
    pub adapt: Option<crate::ui::adapt::AdaptState>,
    /// Lighting setup waiting for confirmation (replace or add): setup, file name.
    pub rig_import: Option<(Rig, String)>,
    /// The user pressed Stop on the MIDI input: do not reconnect by itself.
    pub midi_user_off: bool,
    pub last_auto_check: Option<Instant>,
    /// Show started at login (cached, refreshed when changed).
    pub autostart_show: Option<PathBuf>,
    pub prefs: Prefs,
    pub show_prefs: bool,
    pub update: crate::ui::update::UpdateState,
    pub open_url: Option<String>,
    /// Fingerprint of the project as last saved/opened (to detect unsaved changes).
    pub saved_hash: u64,
    /// Close requested with unsaved changes: ask the user.
    pub confirm_close: bool,
    /// Skip the unsaved-changes check (app is closing for good).
    pub force_close: bool,
    /// "Canali" panel (manual faders) open under the stage.
    pub show_faders: bool,
    /// Channels set by hand in the "Canali" panel; they override the show.
    pub manual: engine::Manual,
    /// Show tab: faders of the DMX channels of the selected scene.
    pub show_cue_faders: bool,
    /// A continuous edit (drag, typing) in an inspector is in progress: it is one undo step.
    pub edit_open: bool,
    /// The models of the project were checked against the library (once per project).
    pub models_checked: bool,
    /// File ▸ New / Open / Demo waiting for the answer about unsaved changes.
    pub confirm_action: Option<FileAction>,
    /// Song (index) waiting for the delete confirmation.
    pub confirm_delete_song: Option<usize>,
    /// "Posizioni" panel (saved moving-head positions) open in the rig tab.
    pub show_positions: bool,
    /// Position being edited.
    pub pos_sel: Option<u32>,
    /// Height of the point the heads aim at when clicking on the floor (m).
    pub pos_height: f32,
    /// Light the heads of the position being edited.
    pub pos_light: bool,
    /// Last position preview sent to the DMX thread.
    pub aim_sent: Option<crate::live::AimPreview>,
    /// Guided search of how the selected moving heads are mounted (rig tab).
    pub calib: Option<Calib>,
    /// Control web app: what it shares with its server thread, and the server when it runs.
    pub web: crate::web::WebHandle,
    pub web_server: Option<crate::web::WebServer>,
    /// The server could not start (e.g. port taken): the message, and when to try again.
    pub web_error: Option<(String, Instant)>,
    pub web_snap_at: Instant,
    /// The phone asks "save / save a copy / not now": after an orientation found from it
    /// (`"calib"`) or after changing positions or fixtures from it (`"edit"`).
    pub web_save_pending: Option<&'static str>,
    /// Saved position being edited from the phone: its id and how it was when opened.
    pub web_pos: Option<(u32, crate::model::AimPosition)>,
    /// Where the fixtures were at the last frame (id, place, hanging): see `follow_rig_moves`.
    pub rig_seen: Vec<(u32, [f32; 3], bool)>,
    /// Last message for the phone: (number, text, is an error).
    pub web_msg: (u64, String, bool),
    /// Unsaved changes, looked at every few seconds for the phone (it serialises the project).
    pub web_dirty: (bool, Instant),
    /// Address to open on the phone.
    pub web_url: String,
    /// Textures of the gobos of the library, drawn in the stage preview.
    pub gobos: crate::gobo::Gobos,
    /// Fixtures imported by the user (local library, OFL format).
    pub local_lib: Vec<crate::ofl::OflEntry>,
    /// OFL files picked for import, waiting for confirmation.
    pub local_import: Option<Vec<crate::ofl::ImportItem>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EdDrag {
    Seek,
    /// None = first downbeat, Some(i) = extra downbeat i.
    Anchor(Option<usize>),
    Boundary(usize),
    Resize(crate::ui::lanes::Lane, f32, f32, usize),
}

pub struct EditorState {
    pub start: f64,
    pub pps: f32,
    pub drag: Option<EdDrag>,
    pub sel: Option<usize>,
    pub follow: bool,
}

pub fn fmt_time(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0).floor();
    let s = t - m * 60.0;
    format!("{:02}:{:05.2}", m as i64, s)
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        open_file: Option<PathBuf>,
    ) -> Self {
        // language first: everything created below uses it
        let stored_prefs: Option<Prefs> = cc
            .storage
            .and_then(|s| s.get_string("prefs"))
            .and_then(|s| serde_json::from_str(&s).ok());
        let lang = std::env::var("LUCI_LANG")
            .ok()
            .or_else(|| stored_prefs.as_ref().map(|p| p.language.clone()))
            .unwrap_or_else(|| "auto".into());
        crate::i18n::set_english(crate::i18n::resolve(&lang));
        setup_style(&cc.egui_ctx);
        let catalog = crate::catalog::builtin();
        let mut path = None;
        let mut project = None;
        // a show file opened by double click (file association set by the installer), or
        // passed with --screenshot to capture that show
        if let Some(f) = open_file {
            if let Ok(pr) = load_project(&f) {
                project = Some(pr);
                path = Some(f);
            }
        }
        if screenshot.is_none() && project.is_none() {
            if let Some(storage) = cc.storage {
                if let Some(p) = storage.get_string("last_project") {
                    let pb = PathBuf::from(p);
                    if let Ok(pr) = load_project(&pb) {
                        project = Some(pr);
                        path = Some(pb);
                    }
                }
            }
        }
        let mut audio = None;
        let mut demo_peaks: Option<Vec<Vec<f32>>> = None;
        let project = match project {
            Some(p) => p,
            None => {
                let (p, a, pk) = demo_project();
                audio = a;
                demo_peaks = Some(pk);
                p
            }
        };
        let shared = Shared::new(project.clone());
        dmx::spawn(shared.clone());
        let mut app = App {
            project,
            path,
            catalog,
            tab: Tab::Show,
            song: 0,
            sel: Sel::None,
            sel_fixture: None,
            shared,
            player: Player::new(),
            audio_for: None,
            midi: MidiIn::new(),
            midi_ports: MidiIn::ports(),
            midi_choice: String::new(),
            dmx_ports: dmx::ports(),
            dmx_choice: String::new(),
            jobs: vec![],
            status: ts("Pronto").into(),
            tl: Timeline {
                pps: 18.0,
                start: 0.0,
                follow: true,
                snap: true,
                add_hit: HitKind::Blinder,
                drag: None,
                hit_mode: false,
                grab: 0.0,
                range: None,
                place: None,
            },
            sel_set: Default::default(),
            plan_drag: None,
            patch_drag: None,
            favorites: vec![],
            ofl: vec![],
            ofl_info: None,
            ofl_rx: None,
            ofl_busy: None,
            ofl_error: None,
            ofl_progress: Arc::new(Mutex::new(0.0)),
            ofl_manual: false,
            ofl_cache: Default::default(),
            ofl_pick: None,
            search: String::new(),
            play_until: None,
            loop_range: None,
            pending_play: None,
            auto_audio_tried: None,
            waves: Default::default(),
            ed: EditorState {
                start: 0.0,
                pps: 22.0,
                drag: None,
                sel: None,
                follow: true,
            },
            metro_key: String::new(),
            adapt: None,
            rig_import: None,
            midi_user_off: false,
            last_auto_check: None,
            autostart_show: crate::autostart::current(),
            prefs: Prefs::default(),
            show_prefs: false,
            update: Default::default(),
            open_url: None,
            edit_def: None,
            info_def: None,
            lab: None,
            lab_close_ask: false,
            catalog_pick: "head-spot-11".into(),
            add_count: 1,
            last_push: Instant::now(),
            last_gen: 0,
            last_realign: Instant::now(),
            screenshot: screenshot.map(|path| Shot {
                path,
                requested: false,
            }),
            frame: 0,
            stage_mode: StageMode::Perspective,
            undo: vec![],
            show_all_groups: false,
            standard_edit: None,
            standard_trying: false,
            test_all: false,
            states: vec![],
            bpb_for_analysis: 4,
            saved_hash: 0,
            confirm_close: false,
            force_close: false,
            show_faders: false,
            manual: Default::default(),
            show_cue_faders: false,
            edit_open: false,
            models_checked: false,
            confirm_action: None,
            confirm_delete_song: None,
            show_positions: false,
            pos_sel: None,
            pos_height: 1.2,
            pos_light: true,
            aim_sent: None,
            calib: None,
            web: Default::default(),
            web_server: None,
            web_error: None,
            web_snap_at: Instant::now(),
            web_save_pending: None,
            web_pos: None,
            rig_seen: vec![],
            web_msg: (0, String::new(), false),
            web_dirty: (false, Instant::now()),
            web_url: String::new(),
            gobos: Default::default(),
            local_lib: crate::ofl::local_dir().map(|d| crate::ofl::scan(&d)).unwrap_or_default(),
            local_import: None,
        };
        if let Some(a) = audio {
            app.player.set_buffer(Some(a));
            app.audio_for = Some(0);
        }
        if let Some(pk) = demo_peaks {
            app.waves.insert(0, pk);
        }
        if let Some(storage) = cc.storage {
            if let Some(f) = storage
                .get_string("favorites")
                .and_then(|s| serde_json::from_str::<Vec<FixtureDef>>(&s).ok())
            {
                app.favorites = f;
            }
            if let Some(p) = storage
                .get_string("prefs")
                .and_then(|s| serde_json::from_str::<Prefs>(&s).ok())
            {
                apply_prefs(&cc.egui_ctx, &p);
                app.prefs = p;
            }
        }
        if app.screenshot.is_none() {
            app.start_ofl(
                if app.prefs.ofl_auto {
                    crate::ofl::Update::IfDue
                } else {
                    crate::ofl::Update::Never
                },
                false,
            );
            app.auto_update_check();
        }
        if app.midi_choice.is_empty() {
            app.midi_choice = app.midi_ports.first().cloned().unwrap_or_default();
        }
        if let Some(p) = app.dmx_ports.first() {
            app.dmx_choice = p.name.clone();
        }
        if app.screenshot.is_some() {
            // optional: LUCI_LAB=<channel> opens the fixture lab on the first library fixture,
            // on the channel whose name has that text
            if let Ok(q) = std::env::var("LUCI_LAB") {
                if let Some(id) = app.project.fixtures.iter().find(|f| crate::ofl::path_of_id(&f.def_id).is_some()).map(|f| f.id) {
                    app.open_lab(id);
                    if let Some(lab) = app.lab.as_mut() {
                        if let Some(i) = lab.chans.iter().position(|c| c.label.to_lowercase().contains(&q.to_lowercase())) {
                            lab.select(i);
                        }
                    }
                }
            }
            // optional: LUCI_TAB=rig|songs|live to check other tabs
            match std::env::var("LUCI_TAB").unwrap_or_default().as_str() {
                "rig" => {
                    app.tab = Tab::Rig;
                    app.stage_mode = StageMode::Plan;
                    app.sel_set = app
                        .project
                        .fixtures
                        .iter()
                        .filter(|f| f.group == GroupKind::BackWash.idx() as u32)
                        .map(|f| f.id)
                        .collect();
                    app.sel_fixture = app.sel_set.iter().next().copied();
                    if let Some(lib) = crate::ofl::lib_dir() {
                        app.ofl_info = crate::ofl::read_info(&lib);
                        app.ofl = crate::ofl::scan(&crate::ofl::fixtures_dir(&lib));
                    }
                    // optional: LUCI_INFO=<search text> opens the data sheet of that library fixture
                    if let Ok(q) = std::env::var("LUCI_INFO") {
                        if let Some(e) = app.ofl.iter().find(|e| e.key.contains(&q.to_lowercase()))
                        {
                            let path = e.path.clone();
                            app.info_def = crate::ofl::load(&path)
                                .ok()
                                .and_then(|v| v.into_iter().next());
                            app.ofl_pick = Some((path, 0));
                            app.search = q;
                        }
                    }
                    app.search = "par".into();
                    // optional: LUCI_FADERS=1 opens the manual channels panel
                    if std::env::var("LUCI_FADERS").is_ok() {
                        app.show_faders = true;
                        app.stage_mode = StageMode::Perspective;
                    }
                    // optional: LUCI_GOBO=<search text> hangs four lights of that library fixture
                    // on the truss, aimed at the floor, each showing another gobo of its wheel
                    if let Ok(q) = std::env::var("LUCI_GOBO") {
                        let found = app.ofl.iter().find(|e| e.key.contains(&q.to_lowercase())).map(|e| e.path.clone());
                        let def = found.and_then(|p| crate::ofl::load(&p).ok()).and_then(|v| v.into_iter().find(|d| d.has(ChannelKind::Gobo)));
                        if let Some(def) = def {
                            app.project.fixtures.clear();
                            app.add_fixtures(def.clone(), 4);
                            let truss = app.project.stage.truss_front;
                            let ids: Vec<u32> = app.project.fixtures.iter().map(|f| f.id).collect();
                            for f in &mut app.project.fixtures {
                                (f.hanging, f.y, f.z) = (true, 1.5, truss);
                            }
                            let ch = |k: ChannelKind| def.channels.iter().position(|c| c.kind == k);
                            for (n, id) in ids.iter().enumerate() {
                                let mut set = |k: ChannelKind, v: u8| {
                                    if let Some(c) = ch(k) {
                                        app.manual.values.insert((*id, c), v);
                                    }
                                };
                                set(ChannelKind::Dimmer, 255);
                                set(ChannelKind::Pan, 212); // towards the back
                                set(ChannelKind::Tilt, 165);
                                if let Some(g) = ch(ChannelKind::Gobo) {
                                    // the (n+2)-th slot of the wheel: after "open"
                                    let cap = def.channels[g].caps.iter().find(|c| c.typ == "WheelSlot" && c.slot as usize == n + 2);
                                    app.manual.values.insert((*id, g), cap.map(|c| c.start).unwrap_or(0));
                                }
                            }
                            app.stage_mode = StageMode::Perspective;
                        }
                    }
                    // optional: LUCI_POSITIONS=1 opens the moving-head positions with one aimed at the singer
                    if std::env::var("LUCI_POSITIONS").is_ok() {
                        app.show_positions = true;
                        app.stage_mode = StageMode::Perspective;
                        app.sel_set.clear();
                        app.sel_fixture = None;
                        let heads: Vec<u32> = app.project.fixtures.iter().filter(|f| f.group == GroupKind::HeadsBack.idx() as u32 || f.group == GroupKind::HeadsFront.idx() as u32).map(|f| f.id).collect();
                        app.project.positions.push(AimPosition { id: 1, name: ts("Cantante").into(), aims: vec![] });
                        app.pos_sel = Some(1);
                        app.sel_set = heads.into_iter().collect();
                        app.aim_position_at([0.0, 1.0, 1.2]);
                        // LUCI_POSITIONS=plan: a second position, every position seen from above
                        if std::env::var("LUCI_POSITIONS").is_ok_and(|v| v == "plan") {
                            app.project.positions.push(AimPosition { id: 2, name: ts("Chitarrista").into(), aims: vec![] });
                            app.pos_sel = Some(2);
                            app.aim_position_at([-2.5, 2.0, 1.2]);
                            app.pos_sel = Some(1);
                            app.stage_mode = StageMode::Plan;
                        }
                    }
                }
                "songs" => app.tab = Tab::Songs,
                "live" => app.tab = Tab::Live,
                _ => {}
            }
            // show a lively moment of the demo: the first chorus
            let mut t = app
                .project
                .songs
                .first()
                .and_then(|s| {
                    s.sections
                        .iter()
                        .find(|x| x.kind == SectionKind::Chorus)
                        .map(|x| x.start + 4.0)
                })
                .unwrap_or(60.0);
            if let Some(s) = app.project.songs.first() {
                // avoid a moment covered by a white flash / blinder
                while s
                    .hits
                    .iter()
                    .any(|h| h.time <= t && t < h.time + h.duration + 1.2)
                    && t < s.duration()
                {
                    t += 0.25;
                }
            }
            app.tl.start = (t - 40.0).max(0.0);
            if let Ok(mut s) = app.shared.lock() {
                s.transport.play_from(t, Instant::now(), false);
            }
            if let Some(i) = app
                .project
                .songs
                .first()
                .and_then(|s| s.cues.iter().rposition(|c| c.time <= t))
            {
                app.sel = Sel::Cue(i);
            }
            // optional: LUCI_LOOP=1 selects three scenes in a row and loops them
            if std::env::var("LUCI_LOOP").is_ok() {
                if let Sel::Cue(i) = app.sel {
                    app.tl.range = Some((app.sel, i + 2));
                    app.loop_range = app.selected_span().map(|(a, b, _)| (a, b));
                }
            }
            // optional: LUCI_CUE_FADERS=1 opens the channels of the shown scene, with one set by hand
            if std::env::var("LUCI_CUE_FADERS").is_ok() {
                app.show_cue_faders = true;
                if let (Sel::Cue(i), Some(f)) = (app.sel, app.project.fixtures.first().map(|f| f.id)) {
                    app.select_fixture(f, false);
                    if let Some(c) = app.project.songs.first_mut().and_then(|s| s.cues.get_mut(i)) {
                        c.set_channel(f, 3, Some(255));
                    }
                }
            }
        }
        app.push_project();
        app.enter_auto_live();
        app.mark_saved();
        app
    }

    // ------------------------------------------------------------ transport

    pub fn now(&self) -> f64 {
        self.shared.lock().map(|s| s.transport.pos()).unwrap_or(0.0)
    }
    pub fn is_playing(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.transport.playing)
            .unwrap_or(false)
    }
    pub fn play(&mut self) {
        self.play_until = None;
        let pos = self.now();
        let dur = self.cur_song().map(|s| s.show_end()).unwrap_or(0.0);
        let pos = if pos >= dur - 0.05 { 0.0 } else { pos };
        // looping: from the start of the loop when outside it
        let pos = match self.loop_range {
            Some((a, b)) if pos < a || pos >= b - 0.05 => a,
            _ => pos,
        };
        // without audio files on this computer (or in rack mode) the lights still run (silent show)
        let has_tracks = !self.project.settings.rack_mode() && self.cur_song().map(crate::relink::song_has_audio).unwrap_or(false);
        if self.audio_for != Some(self.song) && has_tracks {
            // audio not in memory yet (e.g. project just reopened): load it, then start
            if !self.job_running("Carico") && !self.job_running("Analisi") {
                self.start_load(self.song, false);
            }
            self.pending_play = Some((pos, None));
            self.status =
                ts("Carico l'audio delle tracce, la riproduzione parte appena è pronto…").into();
            return;
        }
        if self.audio_for == Some(self.song) {
            self.player.play(pos);
            if !self.player.error.is_empty() {
                self.status = crate::i18n::t(&format!(
                    "Audio: {}",
                    std::mem::take(&mut self.player.error)
                ));
            }
        }
        if let Ok(mut s) = self.shared.lock() {
            s.transport.song = self.song;
            s.transport.play_from(pos, Instant::now(), false);
            self.last_gen = s.transport.gen;
        }
    }
    /// Rack mode on this computer (see `DevicePorts::rack_mode`): turning it on lets go of the
    /// preview audio and of the audio being loaded or analysed. The show goes on.
    pub fn set_rack_mode(&mut self, on: bool) {
        self.project.settings.set_rack_mode(on);
        if on {
            self.player.stop();
            self.player.set_buffer(None);
            self.audio_for = None;
            self.pending_play = None;
            self.jobs.retain(|j| !(j.label.starts_with("Carico") || j.label.starts_with("Analisi") || j.label.starts_with(crate::jobs::REMIX)));
        }
    }
    pub fn pause(&mut self) {
        self.player.stop();
        if let Ok(mut s) = self.shared.lock() {
            s.transport.pause();
            self.last_gen = s.transport.gen;
        }
    }
    pub fn stop(&mut self) {
        self.player.stop();
        if let Ok(mut s) = self.shared.lock() {
            s.transport.stop(false);
            self.last_gen = s.transport.gen;
        }
        self.tl.start = 0.0;
    }
    pub fn seek(&mut self, t: f64) {
        let t = t.max(0.0);
        if self.player.is_playing() {
            self.player.seek(t);
        }
        if let Ok(mut s) = self.shared.lock() {
            s.transport.seek(t);
            self.last_gen = s.transport.gen;
        }
    }
    pub fn select_song(&mut self, i: usize) {
        if i == self.song
            && self
                .shared
                .lock()
                .map(|s| s.transport.song == i)
                .unwrap_or(true)
        {
            return;
        }
        self.song = i.min(self.project.songs.len().saturating_sub(1));
        self.sync_transport_song();
        if self.audio_for != Some(self.song) {
            self.reset_audio();
        }
    }

    /// The transport (and so the DMX output and the Live tab) follows the song shown, stopped.
    pub fn sync_transport_song(&mut self) {
        self.player.stop();
        self.sel = Sel::None;
        self.tl.start = 0.0;
        // what belongs to the previous song's view
        self.pending_play = None;
        self.play_until = None;
        self.loop_range = None;
        self.tl.range = None;
        self.ed.sel = None;
        self.ed.drag = None;
        self.tl.drag = None;
        self.edit_open = false;
        if let Ok(mut s) = self.shared.lock() {
            s.transport.song = self.song;
            s.transport.stop(false);
            self.last_gen = s.transport.gen;
        }
    }

    /// Drop the audio in memory (it will be loaded again when needed).
    pub fn reset_audio(&mut self) {
        self.player.set_buffer(None);
        self.audio_for = None;
        self.auto_audio_tried = None;
        self.waves.clear();
    }

    /// The songs changed under the running jobs (deleted, moved, tracks changed):
    /// their results would land on the wrong song.
    pub fn invalidate_jobs(&mut self) {
        self.jobs.clear();
        self.pending_play = None;
    }

    /// Another project replaces the current one: nothing of the old one may survive.
    pub fn reset_session(&mut self) {
        self.models_checked = false;
        self.stop();
        self.invalidate_jobs();
        self.manual = Default::default();
        self.song = 0;
        self.sync_transport_song();
        self.sel_fixture = None;
        self.sel_set.clear();
        self.edit_def = None;
        self.info_def = None;
        self.pos_sel = None;
        self.web_pos = None;
        self.web_save_pending = None;
        // another project: its heads are where its file says, nothing was moved
        self.rig_seen.clear();
        self.aim_sent = None;
        self.adapt = None;
        self.rig_import = None;
        self.local_import = None;
        self.reset_audio();
        self.undo.clear();
    }

    pub fn cur_song(&self) -> Option<&Song> {
        self.project.songs.get(self.song)
    }
    pub fn cur_song_mut(&mut self) -> Option<&mut Song> {
        self.project.songs.get_mut(self.song)
    }

    pub fn push_undo(&mut self) {
        if let Some(s) = self.cur_song() {
            let snap = s.clone();
            self.undo.push((self.song, snap));
            if self.undo.len() > 40 {
                self.undo.remove(0);
            }
        }
    }
    /// One undo step per continuous edit (drag, typing). `restore` puts the old
    /// value back into a copy of the song; it runs at the first change only.
    pub fn edit_undo(&mut self, changed: bool, restore: impl FnOnce(&mut Song)) {
        if !changed {
            self.edit_open = false;
            return;
        }
        if !self.edit_open {
            self.edit_open = true;
            if let Some(s) = self.cur_song() {
                let mut snap = s.clone();
                restore(&mut snap);
                self.undo.push((self.song, snap));
                if self.undo.len() > 40 {
                    self.undo.remove(0);
                }
            }
        }
    }

    pub fn do_undo(&mut self) {
        let Some((i, s)) = self.undo.pop() else { return };
        if i >= self.project.songs.len() {
            return;
        }
        // the change is undone where it happened
        if i != self.song {
            self.select_song(i);
        }
        self.project.songs[i] = s;
        self.sel = Sel::None;
        self.edit_open = false;
        self.status = ts("Modifica annullata").into();
    }

    pub fn push_project(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            if let Some(m) = s.pending_master.take() {
                self.project.settings.master = m;
            }
            s.project = Arc::new(self.project.clone());
            s.master = self.project.settings.master;
            s.dmx.fps = self.project.settings.dmx_fps;
        }
        self.last_push = Instant::now();
    }

    /// Play the preview between two times (listening to one part of the song).
    pub fn play_range(&mut self, from: f64, until: Option<f64>) {
        let has_tracks = !self.project.settings.rack_mode() && self.cur_song().map(crate::relink::song_has_audio).unwrap_or(false);
        if self.audio_for != Some(self.song) && has_tracks {
            if !self.job_running("Carico") && !self.job_running("Analisi") {
                self.start_load(self.song, false);
            }
            self.pending_play = Some((from, until));
            self.status = ts("Carico l'audio del brano, parte tra un attimo…").into();
            return;
        }
        self.player.stop();
        self.seek(from.max(0.0));
        self.play();
        self.play_until = until;
    }

    // ------------------------------------------------------------ frame

    fn sync_transport(&mut self) {
        let (gen, playing, by_midi, song, pos) = match self.shared.lock() {
            Ok(s) => (
                s.transport.gen,
                s.transport.playing,
                s.transport.by_midi,
                s.transport.song,
                s.transport.pos(),
            ),
            Err(_) => return,
        };
        if gen != self.last_gen {
            self.last_gen = gen;
            if by_midi {
                // MIDI drives the show: no preview audio
                self.player.stop();
                if song != self.song && song < self.project.songs.len() {
                    self.song = song;
                    self.sel = Sel::None;
                }
            }
        }
        if playing
            && !by_midi
            && self.player.is_playing()
            && self.last_realign.elapsed() > Duration::from_millis(500)
        {
            let ap = self.player.position();
            if let Ok(mut s) = self.shared.lock() {
                s.transport.realign(ap);
            }
            self.last_realign = Instant::now();
        }
        if !playing && self.player.is_playing() {
            self.player.stop();
        }
        if playing && !by_midi {
            // loop: back to its start at its end
            if let Some((a, b)) = self.loop_range {
                if pos >= b {
                    self.seek(a);
                }
                return;
            }
            let dur = self.cur_song().map(|s| s.show_end()).unwrap_or(0.0);
            if pos > dur + 0.5 || self.play_until.map(|u| pos >= u).unwrap_or(false) {
                self.pause();
                self.play_until = None;
            }
        }
        if !playing {
            self.play_until = None;
        }
    }

    pub fn compute_states(&mut self) {
        let t = self.now();
        let ((blackout, master, front), identify, shown_song, standard) = self
            .shared
            .lock()
            .map(|mut s| {
                let (bo, fr) = s.out_levels();
                (
                    engine::out_mix(s.master, bo, fr),
                    s.identify.clone().filter(|(_, at)| at.elapsed() < Duration::from_secs(3)).map(|x| x.0),
                    s.transport.song,
                    s.standard_now(),
                )
            })
            .unwrap_or(((false, self.project.settings.master, 0.0), None, self.song, None));
        // blackout and "identify" win over the hand-set channels (as on the DMX output)
        let plain = !blackout && identify.is_none();
        let lit_front = identify.is_none();
        let mut frame = engine::render_frame(&engine::RenderInput {
            project: &self.project,
            catalog: &self.catalog,
            song: self.project.songs.get(shown_song),
            t,
            blackout,
            identify,
            master,
        });
        if let (true, Some((kind, level, since))) = (lit_front, standard) {
            let song = crate::autoshow::standard_song(&self.project, &self.catalog, kind == crate::live::Standard::Fast);
            engine::apply_standard(&self.project, &self.catalog, &mut frame, &song, since, level, master);
        }
        self.states = frame.states;
        if lit_front {
            engine::apply_front_states(&self.project, &mut self.states, front);
        }
        if plain {
            if let Some((aims, light)) = &self.aim_sent {
                engine::apply_aims(&self.project, &mut self.states, aims, *light);
            }
            engine::apply_manual_states(&self.project, &self.catalog, &self.manual, &mut self.states);
        }
    }

    /// Send the manual channels to the DMX thread when they change.
    fn sync_manual(&mut self, before: &engine::Manual) {
        let ids: std::collections::BTreeSet<u32> = self.project.fixtures.iter().map(|f| f.id).collect();
        self.manual.values.retain(|k, _| ids.contains(&k.0));
        if self.manual != *before {
            if let Ok(mut s) = self.shared.lock() {
                s.manual = self.manual.clone();
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.screenshot else {
            return;
        };
        ctx.request_repaint();
        // LUCI_WEB=<seconds>: the control web app is on and the window stays open that long
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let wait = std::env::var("LUCI_WEB").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let waited = START.get_or_init(Instant::now).elapsed() >= Duration::from_secs(wait);
        if self.frame >= 120 && waited && !shot.requested {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let mut image = None;
        ctx.input(|i| {
            for e in &i.raw.events {
                if let egui::Event::Screenshot { image: img, .. } = e {
                    image = Some(img.clone());
                }
            }
        });
        if let Some(img) = image {
            let [w, h] = img.size;
            let mut bytes = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                bytes.extend_from_slice(&p.to_srgba_unmultiplied());
            }
            if let Some(dir) = shot.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = image::save_buffer(
                &shot.path,
                &bytes,
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            ) {
                eprintln!("screenshot: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // safety net
        if self.frame > 1200 && waited {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        let manual_before = self.manual.clone();
        self.handle_close(ctx);
        if !self.models_checked && self.screenshot.is_none() {
            self.models_checked = true;
            self.upgrade_models();
        }
        self.ui_confirm_action(ctx);
        self.poll_jobs();
        self.poll_ofl();
        self.sync_transport();
        if self.last_push.elapsed() > Duration::from_millis(200) {
            self.push_project();
        }
        self.song = self.song.min(self.project.songs.len().saturating_sub(1));
        // keep the preview audio of the current song ready (e.g. after reopening a project).
        // The disk is looked at once per song (relinking or editing the tracks resets this).
        if self.screenshot.is_none()
            && self.audio_for != Some(self.song)
            && self.auto_audio_tried != Some(self.song)
            && !self.job_running("Carico")
            && !self.job_running("Analisi")
            && !self.project.songs.is_empty()
        {
            self.auto_audio_tried = Some(self.song);
            if self.cur_song().map(crate::relink::song_has_audio).unwrap_or(false) {
                self.start_load(self.song, false);
            }
        }
        // rack mode: only the plan seen from above still shows the states of the lights
        if !self.project.settings.rack_mode() || (self.tab == Tab::Rig && self.stage_mode == StageMode::Plan) {
            self.compute_states();
        }
        self.top_bar(ctx);
        self.ui_update_banner(ctx);
        // flash buttons put their channels back every frame while they are held
        self.manual.flash.clear();
        self.lab_keys(ctx);
        match self.tab {
            Tab::Rig => self.ui_rig(ctx),
            Tab::Songs => self.ui_songs(ctx),
            Tab::Show => self.ui_show(ctx),
            Tab::Live => self.ui_live(ctx),
        }
        self.clipboard_keys(ctx);
        if self.tab != Tab::Show && self.tl.place.is_some() {
            self.cancel_place();
        }
        self.ui_adapt(ctx);
        self.ui_rig_import(ctx);
        self.ui_local_import(ctx);
        self.ui_fixture_info(ctx);
        self.ui_lab(ctx);
        self.ui_prefs(ctx);
        self.ui_standard(ctx);
        self.poll_update(ctx);
        self.auto_live_tick();
        self.sync_manual(&manual_before);
        self.web_tick(ctx);
        self.follow_rig_moves();
        self.settle_scene_modes();
        self.sync_aim_preview();
        let busy = self.is_playing() || !self.jobs.is_empty() || self.midi.conn.is_some();
        // rack mode: the status and the time a few times a second are enough (the DMX output
        // and the MIDI have their own threads, the web app asks for a frame when it sends something)
        if busy && !self.project.settings.rack_mode() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        self.handle_screenshot(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.screenshot.is_some() {
            return;
        }
        if let Some(p) = &self.path {
            storage.set_string("last_project", p.display().to_string());
        }
        if let Ok(s) = serde_json::to_string(&self.favorites) {
            storage.set_string("favorites", s);
        }
        if let Ok(s) = serde_json::to_string(&self.prefs) {
            storage.set_string("prefs", s);
        }
    }
}

/// Guided search of how moving heads are mounted: the heads light up at a known pan of
/// their own and the user says where they point on stage.
pub struct Calib {
    pub ids: Vec<u32>,
    /// 1: centre of the pan (gives `pan_home`); 2: a quarter turned (gives `pan_invert`).
    pub step: u8,
    /// The answer of step 2 did not make sense.
    pub retry: bool,
    /// Asked by the control web app: it goes on whatever the window shows.
    pub from_web: bool,
    /// How the heads were, put back on cancel: (id, pan centre, inverted pan).
    pub before: Vec<(u32, crate::model::PanHome, bool)>,
}
