//! The project file: settings, timeline view, and everything it holds.

use super::*;
use serde::{Deserialize, Serialize};

/// Heights and visibility of the timeline lanes (saved with the project).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct ViewSettings {
    pub sec_h: f32,
    pub cue_h: f32,
    pub hit_h: f32,
    pub energy_h: f32,
    pub track_h: f32,
    pub show_energy: bool,
    pub stage_frac: f32,
}

impl Default for ViewSettings {
    fn default() -> Self {
        ViewSettings { sec_h: 28.0, cue_h: 30.0, hit_h: 24.0, energy_h: 44.0, track_h: 26.0, show_energy: true, stage_frac: 0.46 }
    }
}

/// What belongs to one computer: the MIDI input, the DMX interface and how the Live tab
/// is drawn there.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DevicePorts {
    pub midi: String,
    pub dmx: String,
    /// Rack mode: this computer (the one in the rack) only runs the show. No 3D preview in
    /// any tab, no DMX monitor, no audio (no loading, preview, analysis), the window refreshed
    /// a few times a second. The DMX output renders on its own thread: the lights are the same.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rack_mode: bool,
}

/// Name of this computer: the key of its ports in `Settings::device_ports`.
pub fn computer_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let env = ["COMPUTERNAME", "HOSTNAME"].iter().filter_map(|k| std::env::var(k).ok()).map(|s| s.trim().to_string()).find(|s| !s.is_empty());
        env.or_else(|| {
            let out = std::process::Command::new("hostname").output().ok()?;
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (!s.is_empty()).then_some(s)
        })
        .unwrap_or_else(|| "?".into())
    })
}

/// What the notes of the exported MIDI files say, and how the MIDI input reads them.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum MidiSync {
    /// Time markers every `live::MARKER_EVERY` seconds: the show can change (scenes added,
    /// removed, moved) without exporting the files again.
    Time,
    /// One note at the start of every scene (note n = scene n): files of older versions.
    Scenes,
}

/// Projects saved before the time markers: their files in the player have scene notes.
fn older_sync() -> MidiSync {
    MidiSync::Scenes
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// 0 = any channel, 1..=16
    pub midi_channel: u8,
    pub dmx_fps: u32,
    pub claude_command: String,
    pub stop_note_at_end: bool,
    /// What the notes of the exported files say (new projects: time markers).
    #[serde(default = "older_sync")]
    pub midi_sync: MidiSync,
    pub master: f32,
    /// MIDI input and DMX interface last used on each computer, by computer name: the ports
    /// have other names on another computer (the project goes from home to the rack).
    pub device_ports: std::collections::BTreeMap<String, DevicePorts>,
    /// Older files: the ports of one computer, used on a computer that has none of its own
    /// (no longer saved).
    #[serde(skip_serializing)]
    pub midi_port: String,
    #[serde(skip_serializing)]
    pub dmx_port: String,
    /// Opening the project goes straight to Live and connects MIDI/DMX by itself.
    pub auto_live: bool,
    /// If the remembered MIDI port is missing, use the first available one.
    pub any_midi_port: bool,
    /// The control web app on the local network is on (it starts whenever the project is open).
    pub web_remote: bool,
    /// TCP port of the control web app.
    pub web_port: u16,
    /// Code that turns on the admin mode of the control web app on a device (connections,
    /// lights, stage, test without player); without it the page shows only the live.
    pub web_code: String,
    /// The standard scenes of the control web app (fast and slow, lit over the show when it
    /// goes wrong) as edited here; none: made by the rules of the automatic show for the rig.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_fast: Option<Cue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_slow: Option<Cue>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            midi_channel: 16,
            dmx_fps: 40,
            claude_command: "claude".to_string(),
            stop_note_at_end: true,
            midi_sync: MidiSync::Time,
            master: 1.0,
            device_ports: Default::default(),
            midi_port: String::new(),
            dmx_port: String::new(),
            auto_live: false,
            any_midi_port: true,
            web_remote: false,
            web_port: crate::web::DEFAULT_PORT,
            web_code: crate::web::new_code(),
            standard_fast: None,
            standard_slow: None,
        }
    }
}

impl Settings {
    /// The ports remembered for `computer` (those of an older file if it has none).
    pub fn ports_on(&self, computer: &str) -> DevicePorts {
        self.device_ports.get(computer).cloned().unwrap_or_else(|| DevicePorts { midi: self.midi_port.clone(), dmx: self.dmx_port.clone(), ..Default::default() })
    }
    /// The ports remembered for this computer.
    pub fn ports(&self) -> DevicePorts {
        self.ports_on(computer_name())
    }
    pub fn set_ports_on(&mut self, computer: &str, f: impl FnOnce(&mut DevicePorts)) {
        let mut p = self.ports_on(computer);
        f(&mut p);
        self.device_ports.insert(computer.to_string(), p);
    }
    /// Remember the MIDI input used on this computer.
    pub fn set_midi_port(&mut self, port: String) {
        self.set_ports_on(computer_name(), |p| p.midi = port);
    }
    /// Remember the DMX interface used on this computer.
    pub fn set_dmx_port(&mut self, port: String) {
        self.set_ports_on(computer_name(), |p| p.dmx = port);
    }
    /// Rack mode on this computer (see `DevicePorts::rack_mode`).
    pub fn rack_mode(&self) -> bool {
        self.ports().rack_mode
    }
    pub fn set_rack_mode(&mut self, on: bool) {
        self.set_ports_on(computer_name(), |p| p.rack_mode = on);
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Project {
    /// Opened from a file of an older version, which got a new admin code: the project
    /// counts as changed, so that the code is saved (and stays the same at the next opening).
    #[serde(skip)]
    pub new_web_code: bool,
    pub name: String,
    pub stage: Stage,
    pub custom_defs: Vec<FixtureDef>,
    pub fixtures: Vec<FixtureInstance>,
    pub songs: Vec<Song>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub next_id: u32,
    #[serde(default)]
    pub view: ViewSettings,
    /// Fixture groups (older files: the default ones).
    #[serde(default = "default_groups")]
    pub groups: Vec<GroupDef>,
    /// Saved moving-head positions, valid for the whole show.
    #[serde(default)]
    pub positions: Vec<AimPosition>,
    /// Next ids of groups and positions (ids are not reused).
    #[serde(default)]
    pub next_group_id: u32,
    #[serde(default)]
    pub next_position_id: u32,
}

/// A lighting setup on its own (to convert a show to other lights).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Rig {
    pub stage: Stage,
    pub custom_defs: Vec<FixtureDef>,
    pub fixtures: Vec<FixtureInstance>,
    #[serde(default = "default_groups")]
    pub groups: Vec<GroupDef>,
    #[serde(default)]
    pub positions: Vec<AimPosition>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            new_web_code: false,
            name: "Nuovo show".into(),
            stage: Stage::default(),
            custom_defs: vec![],
            fixtures: vec![],
            songs: vec![],
            settings: Settings::default(),
            next_id: 1,
            view: ViewSettings::default(),
            groups: default_groups(),
            positions: vec![],
            next_group_id: GroupKind::ALL.len() as u32,
            next_position_id: 1,
        }
    }
}

impl Project {
    pub fn fix(&mut self) {
        // groups: ids below the cap, no duplicates
        let mut seen = std::collections::BTreeSet::new();
        self.groups.retain(|g| g.id < MAX_GROUPS && seen.insert(g.id));
        // every fixture belongs to an existing group
        let missing: Vec<u32> = self.fixtures.iter().map(|f| f.group).filter(|g| self.group(*g).is_none()).collect();
        for id in missing {
            if self.group(id).is_none() {
                let kind = GroupKind::ALL.get(id as usize).copied().unwrap_or(GroupKind::Extra);
                let name = if (id as usize) < GroupKind::ALL.len() { String::new() } else { crate::i18n::t(&format!("Gruppo {}", id)) };
                self.groups.push(GroupDef { id, name, kind, scenes: SceneMode::Unset });
            }
        }
        self.next_group_id = self.next_group_id.max(self.groups.iter().map(|g| g.id + 1).max().unwrap_or(0));
        self.next_position_id = self.next_position_id.max(self.positions.iter().map(|p| p.id + 1).max().unwrap_or(0));
        let slots = self.look_slots();
        for s in &mut self.songs {
            for c in &mut s.cues {
                c.fix(slots);
            }
            s.sort();
        }
        let max = self.fixtures.iter().map(|f| f.id).max().unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
        self.prune_fixture_refs();
    }

    /// Forget what refers to lights that are no longer there (saved positions,
    /// channels set by hand in the scenes).
    pub fn prune_fixture_refs(&mut self) {
        let ids: std::collections::BTreeSet<u32> = self.fixtures.iter().map(|f| f.id).collect();
        for p in &mut self.positions {
            p.aims.retain(|a| ids.contains(&a.fixture));
        }
        for s in &mut self.songs {
            for c in &mut s.cues {
                c.channels.retain(|x| ids.contains(&x.fixture));
            }
        }
    }

    pub fn remove_fixtures(&mut self, ids: &std::collections::BTreeSet<u32>) {
        self.fixtures.retain(|f| !ids.contains(&f.id));
        self.prune_fixture_refs();
    }
    pub fn def<'a>(&'a self, catalog: &'a [FixtureDef], id: &str) -> Option<&'a FixtureDef> {
        self.custom_defs.iter().find(|d| d.id == id).or_else(|| catalog.iter().find(|d| d.id == id))
    }
    /// First free DMX address after all patched fixtures.
    pub fn next_address(&self, catalog: &[FixtureDef]) -> u16 {
        let mut end = 1u16;
        for f in &self.fixtures {
            let n = self.def(catalog, &f.id_def()).map(|d| d.footprint()).unwrap_or(1);
            end = end.max(f.address + n);
        }
        end.min(512)
    }

    // ------------------------------------------------------------ groups

    pub fn group(&self, id: u32) -> Option<&GroupDef> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn group_kind(&self, id: u32) -> GroupKind {
        self.group(id).map(|g| g.kind).unwrap_or(GroupKind::Extra)
    }
    /// Number of looks every cue needs (highest group id + 1).
    pub fn look_slots(&self) -> usize {
        self.groups.iter().map(|g| g.id as usize + 1).max().unwrap_or(0).max(GroupKind::ALL.len())
    }
    /// The group new fixtures of this kind go to: the default one, else the first
    /// of that kind, else a new one.
    pub fn ensure_group(&mut self, kind: GroupKind) -> u32 {
        let found = self
            .groups
            .iter()
            .find(|g| g.kind == kind && g.id as usize == kind.idx() && g.name.is_empty())
            .or_else(|| self.groups.iter().find(|g| g.kind == kind))
            .map(|g| g.id);
        found.unwrap_or_else(|| self.add_group(String::new(), kind))
    }
    /// New id: never one used before, so a restored undo step cannot meet an unrelated group
    /// (only when all the ids were used up, the smallest free one).
    pub fn add_group(&mut self, name: String, kind: GroupKind) -> u32 {
        let next = self.next_group_id.max(self.groups.iter().map(|g| g.id + 1).max().unwrap_or(0));
        let id = if next < MAX_GROUPS { next } else { (0..MAX_GROUPS).find(|i| self.group(*i).is_none()).unwrap_or(MAX_GROUPS - 1) };
        self.next_group_id = id + 1;
        self.groups.push(GroupDef { id, name, kind, scenes: SceneMode::Unset });
        let slots = self.look_slots();
        for s in &mut self.songs {
            for c in &mut s.cues {
                c.fix(slots);
            }
        }
        id
    }
    /// Decide where the look of the groups not decided yet (`SceneMode::Unset`) comes from,
    /// once they have lights: automatic when the show is already programmed and no scene
    /// lights them (lights added to a show programmed without them), else programmed (also
    /// all of them while no scene lights anything: the show is still to be programmed).
    /// The ids of the groups that became automatic.
    pub fn settle_scene_modes(&mut self) -> Vec<u32> {
        let pending: Vec<usize> = (0..self.groups.len())
            .filter(|&i| self.groups[i].scenes == SceneMode::Unset && self.fixtures.iter().any(|f| f.group == self.groups[i].id))
            .collect();
        if pending.is_empty() {
            return vec![];
        }
        let cues: Vec<&Cue> = self.songs.iter().flat_map(|s| &s.cues).filter(|c| !c.dark).collect();
        let programmed = cues.iter().any(|c| c.looks.iter().any(|l| l.intensity > 0.0));
        let mut auto = vec![];
        for i in pending {
            let id = self.groups[i].id;
            let lit = cues.iter().any(|c| c.looks.get(id as usize).is_some_and(|l| l.intensity > 0.0));
            let mode = if lit || !programmed { SceneMode::Programmed } else { SceneMode::auto_for(self.groups[i].kind) };
            if mode.is_auto() {
                auto.push(id);
            }
            self.groups[i].scenes = mode;
        }
        auto
    }
    /// Remove an empty group; its look in every scene goes back to "off".
    pub fn remove_group(&mut self, id: u32) {
        if self.fixtures.iter().any(|f| f.group == id) {
            return;
        }
        self.groups.retain(|g| g.id != id);
        for s in &mut self.songs {
            for c in &mut s.cues {
                if let Some(l) = c.looks.get_mut(id as usize) {
                    *l = GroupLook::default();
                }
            }
        }
    }

    // ------------------------------------------------------------ positions

    pub fn position(&self, id: u32) -> Option<&AimPosition> {
        self.positions.iter().find(|p| p.id == id)
    }
    /// Ids of positions are never reused (a restored undo step could recall a different one).
    pub fn new_position_id(&mut self) -> u32 {
        let id = self.next_position_id.max(self.positions.iter().map(|p| p.id + 1).max().unwrap_or(0)).max(1);
        self.next_position_id = id + 1;
        id
    }

    /// After the fixtures `ids` were moved on stage (or hung / set on the floor): their aims
    /// in the saved positions point again at the same point on stage. Aims without a point
    /// (pointing in the air) keep their direction.
    pub fn reaim_positions(&mut self, ids: &[u32]) {
        for p in &mut self.positions {
            for a in p.aims.iter_mut().filter(|a| ids.contains(&a.fixture)) {
                let (Some(t), Some(f)) = (a.target, self.fixtures.iter().find(|f| f.id == a.fixture)) else { continue };
                (a.pan, a.tilt) = aim_at_near(f, t, a.pan);
            }
        }
    }

    /// After pan / tilt of `ids` in the position at `pi` were set by hand: see `Aim::retarget`.
    pub fn retarget_aims(&mut self, pi: usize, ids: &[u32]) {
        let Some(p) = self.positions.get_mut(pi) else { return };
        for a in p.aims.iter_mut().filter(|a| ids.contains(&a.fixture)) {
            if let Some(f) = self.fixtures.iter().find(|f| f.id == a.fixture) {
                a.retarget(f);
            }
        }
    }

    /// After fixtures got another model: the channels set by hand in the scenes
    /// move to the channel of the new model that does the same thing; the others
    /// are dropped. `old` is the model each fixture had (by fixture id).
    pub fn remap_fixture_channels(&mut self, old: &[(u32, FixtureDef)], new: &FixtureDef) {
        for (id, od) in old {
            let map = channel_map(od, new);
            for s in &mut self.songs {
                for c in &mut s.cues {
                    c.channels.retain_mut(|x| {
                        if x.fixture != *id {
                            return true;
                        }
                        match map.get(x.ch as usize).copied().flatten() {
                            Some(n) => {
                                x.ch = n as u16;
                                true
                            }
                            None => false,
                        }
                    });
                }
            }
        }
    }
}
