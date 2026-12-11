//! Fixtures on stage: groups, saved moving-head positions, placement and the stage itself.

use super::*;
use crate::i18n::ts;
use serde::{Deserialize, Serialize};

/// Kind of a fixture group: tells the automatic show and the hits what the
/// group is for (several groups can be of the same kind).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum GroupKind {
    FrontWash,
    BackWash,
    Blinders,
    HeadsFront,
    HeadsBack,
    Strobes,
    Bars,
    Extra,
}

impl GroupKind {
    pub const ALL: [GroupKind; 8] = [
        GroupKind::FrontWash,
        GroupKind::BackWash,
        GroupKind::Blinders,
        GroupKind::HeadsFront,
        GroupKind::HeadsBack,
        GroupKind::Strobes,
        GroupKind::Bars,
        GroupKind::Extra,
    ];
    pub fn label(self) -> &'static str {
        match self {
            GroupKind::FrontWash => ts("Wash frontale"),
            GroupKind::BackWash => ts("Controluce (PAR dietro)"),
            GroupKind::Blinders => ts("Accecatori"),
            GroupKind::HeadsFront => ts("Teste mobili davanti"),
            GroupKind::HeadsBack => ts("Teste mobili dietro"),
            GroupKind::Strobes => ts("Strobo"),
            GroupKind::Bars => ts("Barre LED"),
            GroupKind::Extra => ts("Altro"),
        }
    }
    pub fn idx(self) -> usize {
        GroupKind::ALL.iter().position(|g| *g == self).unwrap_or(0)
    }
}

/// Where the look of a group in the scenes comes from: programmed scene by scene, or made
/// on the fly from the other groups of every scene (see `crate::follow`). The automatic
/// ones let lights added for one venue (front PARs, washes above the band, LED bars) work
/// with a show programmed without them, and follow it when it is edited.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default, Hash)]
pub enum SceneMode {
    /// Not decided yet: programmed, until lights come into a group that no scene lights
    /// (see `Project::settle_scene_modes`).
    #[default]
    Unset,
    Programmed,
    /// Steady warm white, as bright as the scene: the band is seen.
    Front,
    /// The colours (and the effect) of the scene.
    Same,
    /// Colours that go well with those of the scene (near tones).
    Matching,
}

impl SceneMode {
    pub const CHOICES: [SceneMode; 4] = [SceneMode::Programmed, SceneMode::Front, SceneMode::Same, SceneMode::Matching];
    pub fn label(self) -> &'static str {
        match self {
            SceneMode::Unset | SceneMode::Programmed => ts("Programmato nelle scene"),
            SceneMode::Front => ts("Auto: luce frontale"),
            SceneMode::Same => ts("Auto: colori della scena"),
            SceneMode::Matching => ts("Auto: colori abbinati"),
        }
    }
    pub fn is_auto(self) -> bool {
        !matches!(self, SceneMode::Unset | SceneMode::Programmed)
    }
    /// The automatic mode a group of this kind takes when its lights are dark in every
    /// scene (blinders and strobes are for the hits: they stay programmed).
    pub fn auto_for(kind: GroupKind) -> SceneMode {
        match kind {
            GroupKind::FrontWash => SceneMode::Front,
            GroupKind::Blinders | GroupKind::Strobes => SceneMode::Programmed,
            _ => SceneMode::Same,
        }
    }
}

fn is_unset(m: &SceneMode) -> bool {
    *m == SceneMode::Unset
}

/// A group of fixtures the show is programmed on. The first ones (ids 0..8)
/// are the default groups, one per kind, so older shows keep working.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct GroupDef {
    /// Index of the group's look in every cue.
    pub id: u32,
    /// Empty: the name of the kind (follows the language).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub kind: GroupKind,
    #[serde(default, skip_serializing_if = "is_unset")]
    pub scenes: SceneMode,
}

impl GroupDef {
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            self.kind.label().to_string()
        } else {
            self.name.clone()
        }
    }
}

pub fn default_groups() -> Vec<GroupDef> {
    GroupKind::ALL.iter().enumerate().map(|(i, k)| GroupDef { id: i as u32, name: String::new(), kind: *k, scenes: SceneMode::Unset }).collect()
}

/// Group ids are below this (a damaged file cannot ask for a huge number of looks).
pub const MAX_GROUPS: u32 = 256;

/// Group of a fixture: a group id, or (older files) the name of a kind.
fn de_group<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Id(u32),
        Kind(GroupKind),
    }
    Ok(match Any::deserialize(d)? {
        Any::Id(i) => i.min(MAX_GROUPS - 1),
        Any::Kind(k) => k.idx() as u32,
    })
}

/// Where one moving head points in a saved position.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Aim {
    pub fixture: u32,
    pub pan: f32,
    /// Degrees from vertical, + = towards the audience.
    pub tilt: f32,
    /// Point on stage it was aimed at by clicking (x, depth, height), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<[f32; 3]>,
}

/// A named position for moving heads ("Cantante", "X in aria"…), valid for the
/// whole show: scenes recall it by id.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct AimPosition {
    pub id: u32,
    pub name: String,
    pub aims: Vec<Aim>,
}

impl AimPosition {
    pub fn aim(&self, fixture: u32) -> Option<&Aim> {
        self.aims.iter().find(|a| a.fixture == fixture)
    }
}

fn wrap180(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// Direction of the beam of a head at (pan, tilt), directions on stage (x, depth, height).
pub fn beam_vector(pan: f32, tilt: f32, hanging: bool) -> [f32; 3] {
    let t = tilt.to_radians();
    let p = pan.to_radians();
    let z = if hanging { -t.cos() } else { t.cos() };
    [t.sin() * p.sin(), -t.sin() * p.cos(), z]
}

/// Pan and tilt that point a fixture at a point on stage (inverse of `beam_vector`).
/// Of the two equivalent answers, the one with the pan nearer to `near`.
pub fn aim_at_near(f: &FixtureInstance, target: [f32; 3], near: f32) -> (f32, f32) {
    let v = [target[0] - f.x, target[1] - f.y, target[2] - f.z];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-4);
    let up = if f.hanging { -v[2] / len } else { v[2] / len };
    let tilt = up.clamp(-1.0, 1.0).acos().to_degrees();
    let pan = v[0].atan2(-v[1]).to_degrees();
    let alt = (wrap180(pan + 180.0), -tilt);
    let off = |p: f32| wrap180(p - near).abs();
    if off(alt.0) < off(pan) {
        alt
    } else {
        (pan, tilt)
    }
}

/// Pan and tilt that point a fixture at a point on stage, the pan nearer to its rest pan.
pub fn aim_at(f: &FixtureInstance, target: [f32; 3]) -> (f32, f32) {
    aim_at_near(f, target, f.aim_pan)
}

/// Where the beam of a head at (pan, tilt) meets the horizontal plane at `height`, if it
/// goes there (not behind the head, not almost parallel, not too far away).
pub fn beam_hit(f: &FixtureInstance, pan: f32, tilt: f32, height: f32) -> Option<[f32; 3]> {
    let d = beam_vector(pan, tilt, f.hanging);
    if d[2].abs() < 1e-3 {
        return None;
    }
    let k = (height - f.z) / d[2];
    if !(0.05..=60.0).contains(&k) {
        return None;
    }
    Some([f.x + d[0] * k, f.y + d[1] * k, height])
}

impl Aim {
    /// After pan / tilt were set by hand: the point the beam now falls on (at the height of
    /// the old point, else on the floor), so that the aim follows the head when it is moved.
    pub fn retarget(&mut self, f: &FixtureInstance) {
        let h = self.target.map(|t| t[2]).unwrap_or(0.0);
        self.target = beam_hit(f, self.pan, self.tilt, h).or_else(|| beam_hit(f, self.pan, self.tilt, 0.0));
    }
}

/// Where a moving head points at the centre of its pan, as seen from the audience. It
/// depends on how the head is mounted (e.g. with the display towards the audience to
/// hide the cables, the centre of the pan points to one side).
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Default)]
pub enum PanHome {
    #[default]
    Audience,
    Right,
    Back,
    Left,
}

impl PanHome {
    pub const ALL: [PanHome; 4] = [PanHome::Audience, PanHome::Right, PanHome::Back, PanHome::Left];
    /// The pan of the show (0 = towards the audience, + = towards the right) this direction is.
    pub fn degrees(self) -> f32 {
        match self {
            PanHome::Audience => 0.0,
            PanHome::Right => 90.0,
            PanHome::Back => 180.0,
            PanHome::Left => -90.0,
        }
    }
    /// The direction turned by a quarter, + = like a positive pan.
    pub fn quarter(self, positive: bool) -> PanHome {
        let i = PanHome::ALL.iter().position(|d| *d == self).unwrap_or(0);
        PanHome::ALL[(i + if positive { 1 } else { 3 }) % 4]
    }
    pub fn label(self) -> &'static str {
        match self {
            PanHome::Audience => ts("verso il pubblico"),
            PanHome::Right => ts("verso destra"),
            PanHome::Back => ts("verso il fondale"),
            PanHome::Left => ts("verso sinistra"),
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_audience(d: &PanHome) -> bool {
    *d == PanHome::Audience
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct FixtureInstance {
    pub id: u32,
    pub def_id: String,
    pub name: String,
    /// DMX start address 1..=512
    pub address: u16,
    /// Position in meters: x = left(-)/right(+) seen from the audience,
    /// y = depth (0 = front edge, grows towards the back), z = height.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Hanging upside down from a truss.
    pub hanging: bool,
    /// Id of the group (see `Project::groups`).
    #[serde(deserialize_with = "de_group")]
    pub group: u32,
    /// Static aim (for non-moving fixtures) / home pan for moving heads, degrees.
    #[serde(default)]
    pub aim_pan: f32,
    /// Degrees away from the vertical, positive = towards the audience.
    #[serde(default)]
    pub aim_tilt: f32,
    /// Moving heads: how the head is mounted. The show, the preview and the saved positions
    /// speak of directions on stage; only the DMX output turns them into the head's own pan
    /// and tilt (see `engine::to_head`).
    #[serde(default, skip_serializing_if = "is_audience")]
    pub pan_home: PanHome,
    /// The pan turns the other way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pan_invert: bool,
    /// The tilt turns the other way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tilt_invert: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Stage {
    pub width: f32,
    pub depth: f32,
    pub truss_front: f32,
    pub truss_back: f32,
}

impl Default for Stage {
    fn default() -> Self {
        Stage { width: 10.0, depth: 6.0, truss_front: 4.5, truss_back: 5.0 }
    }
}

impl FixtureInstance {
    pub fn id_def(&self) -> String {
        self.def_id.clone()
    }
}


pub fn auto_group(kind: FixtureKind, y: f32, depth: f32) -> GroupKind {
    let back = y > depth * 0.45;
    match kind {
        FixtureKind::Blinder => GroupKind::Blinders,
        FixtureKind::Strobe => GroupKind::Strobes,
        FixtureKind::LedBar => GroupKind::Bars,
        FixtureKind::Par => {
            if back {
                GroupKind::BackWash
            } else {
                GroupKind::FrontWash
            }
        }
        FixtureKind::MovingBeam | FixtureKind::MovingSpot | FixtureKind::MovingWash => {
            if back {
                GroupKind::HeadsBack
            } else {
                GroupKind::HeadsFront
            }
        }
        FixtureKind::Other => GroupKind::Extra,
    }
}
