//! Automatic light-show programming from the analysis, with built-in rules
//! or by asking the locally installed Claude Code (`claude -p`).

use crate::model::*;
use serde_json::{json, Value};

/// Palettes by family of tones: a song keeps one family (see `ColorMood`), its parts take
/// different palettes of it. In every palette the first colour is the main one.
const COLD: &[[[u8; 3]; 3]] = &[
    [[30, 80, 255], [0, 200, 255], [160, 220, 255]], // ice
    [[0, 110, 255], [0, 230, 200], [0, 60, 160]],    // ocean
    [[90, 0, 255], [40, 60, 255], [170, 0, 255]],    // violet
    [[0, 40, 200], [0, 150, 255], [110, 0, 255]],    // night
    [[0, 210, 255], [190, 235, 255], [0, 120, 255]], // arctic
    [[0, 230, 160], [0, 170, 255], [110, 255, 210]], // aqua green
];
const WARM: &[[[u8; 3]; 3]] = &[
    [[255, 40, 0], [255, 140, 0], [255, 210, 80]],  // fire
    [[255, 0, 0], [200, 0, 40], [255, 70, 40]],     // red
    [[255, 110, 0], [255, 170, 30], [255, 50, 0]],  // amber
    [[255, 80, 30], [255, 0, 70], [255, 170, 60]],  // sunset
    [[255, 180, 50], [255, 120, 10], [255, 225, 140]], // gold
    [[160, 255, 0], [255, 140, 0], [255, 200, 40]], // lime and orange
];
/// Red and blue beams together: they suit the energetic parts of a rock song.
const RED_BLUE: [[u8; 3]; 3] = [[255, 0, 0], [0, 40, 255], [220, 0, 30]];
/// The palettes of the "mixed" colours (the parts of a song in different families).
const MIXED: &[[[u8; 3]; 3]] = &[
    [[30, 80, 255], [0, 200, 255], [160, 220, 255]], // 0 ice
    [[255, 40, 0], [255, 140, 0], [255, 210, 80]],   // 1 fire
    [[255, 0, 140], [140, 0, 255], [255, 90, 200]],  // 2 magenta
    [[0, 110, 255], [0, 255, 170], [0, 60, 160]],    // 3 ocean
    [[255, 80, 30], [255, 0, 110], [255, 170, 60]],  // 4 sunset
    [[40, 255, 80], [0, 170, 120], [190, 255, 60]],  // 5 forest
    [[120, 0, 255], [210, 0, 255], [60, 40, 255]],   // 6 violet
    [[255, 0, 0], [200, 0, 40], [255, 70, 40]],      // 7 red
    [[0, 255, 60], [150, 255, 0], [0, 180, 255]],    // 8 lime (rhythmic songs)
    [[0, 255, 170], [0, 200, 120], [0, 150, 255]],   // 9 aqua green (calm songs)
];
const NEON: &[[[u8; 3]; 3]] = &[
    [[255, 0, 140], [140, 0, 255], [255, 90, 200]], // magenta
    [[255, 0, 200], [0, 220, 255], [140, 0, 255]],  // neon
    [[0, 230, 255], [255, 0, 160], [80, 0, 255]],   // cyber
    [[170, 0, 255], [255, 0, 120], [0, 180, 255]],  // ultraviolet
    [[0, 255, 80], [255, 0, 180], [0, 220, 255]],   // acid green
];

const WARM_WHITE: [u8; 3] = [255, 214, 170];
const NEUTRAL_WHITE: [u8; 3] = [240, 240, 255];

/// A reproducible pseudo random number: the same song gives the same show.
fn rnd(a: u64, b: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_add(0x7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 29)
}

fn seed(s: &str) -> usize {
    s.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize))
}

fn lighten(c: [u8; 3], k: f32) -> [u8; 3] {
    [
        (c[0] as f32 + (255.0 - c[0] as f32) * k) as u8,
        (c[1] as f32 + (255.0 - c[1] as f32) * k) as u8,
        (c[2] as f32 + (255.0 - c[2] as f32) * k) as u8,
    ]
}

pub struct Pals {
    cool: [[u8; 3]; 3],
    verse: [[u8; 3]; 3],
    chorus: [[u8; 3]; 3],
    other: [[u8; 3]; 3],
    /// White of the front wash (it lights the faces): warmer in warm songs.
    front: [u8; 3],
    /// Energetic parts may have red and blue beams together.
    red_blue: bool,
}

impl Pals {
    /// Every colour the song uses, and white: where a second group of moving heads takes a
    /// colour that stands out from the first one.
    fn pool(&self) -> Vec<[u8; 3]> {
        let mut v: Vec<[u8; 3]> = vec![];
        let extra: &[[u8; 3]] = if self.red_blue { &RED_BLUE } else { &[] };
        // the main colours of the palettes (the third one is a shade of them)
        for c in self.verse[..2].iter().chain(&self.chorus[..2]).chain(&self.other[..2]).chain(&self.cool[..2]).chain(extra).chain(&[[255, 255, 255]]) {
            if !v.contains(c) {
                v.push(*c);
            }
        }
        v
    }
}

/// How different two colours look: mostly the hue (a red and a blue: far; two blues: near),
/// and white against a saturated colour. 0..~1.
pub fn colour_distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let hsv = |c: [u8; 3]| {
        let [r, g, b] = c.map(|x| x as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let d = mx - mn;
        let h = if d <= 0.0 {
            0.0
        } else if mx == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if mx == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h, if mx > 0.0 { d / mx } else { 0.0 })
    };
    let ((ha, sa), (hb, sb)) = (hsv(a), hsv(b));
    let dh = (ha - hb).abs();
    let dh = dh.min(360.0 - dh) / 180.0;
    dh * sa.min(sb) + (sa - sb).abs() * 0.8
}

/// The colours of a song: the choice of the user; "by the mood" becomes one family of tones
/// that suits its character (energetic rock: warm; ballads, dance and quiet songs: cold).
pub fn song_mood(song: &Song) -> ColorMood {
    if song.mood != ColorMood::Auto {
        return song.mood;
    }
    auto_mood(song.analysis.as_ref())
}

/// The family of tones that suits a song, from its analysis.
pub fn auto_mood(a: Option<&Analysis>) -> ColorMood {
    let Some(a) = a else { return ColorMood::Contrast };
    let ch = a.character.as_str();
    if ch.starts_with("Rock") {
        ColorMood::Warm
    } else if ch.starts_with("Ballad") || ch.starts_with("Dance") {
        ColorMood::Cold
    } else if a.mean_intensity >= 0.45 || a.bpm >= 118.0 {
        ColorMood::Warm
    } else {
        ColorMood::Cold
    }
}

type Pal = [[u8; 3]; 3];

/// Palettes of the parts with "mixed" colours, by the character of the song: (verse, chorus,
/// other, intro).
fn mixed_palettes(song: &Song) -> (Pal, Pal, Pal, Pal) {
    let ch = song.analysis.as_ref().map(|a| a.character.clone()).unwrap_or_default();
    let s = seed(&song.name);
    let pick = |opts: &[usize], k: usize| MIXED[opts[(s + k) % opts.len()]];
    let (verse, chorus, other) = if ch.starts_with("Rock") {
        (pick(&[0, 3, 6, 8], 0), pick(&[1, 7, 4, 8], 1), pick(&[2, 6, 8], 2))
    } else if ch.starts_with("Ballad") {
        (pick(&[0, 3, 9], 0), pick(&[6, 2, 4, 9], 1), pick(&[5, 3, 9], 2))
    } else if ch.starts_with("Dance") {
        (pick(&[3, 6, 8], 0), pick(&[2, 4, 5, 8], 1), pick(&[0, 1, 8], 2))
    } else {
        (pick(&[0, 3, 5, 6, 9], 0), pick(&[1, 2, 4, 7, 8], 1), pick(&[6, 5, 2, 8], 2))
    };
    (verse, chorus, other, pick(&[0, 6, 3, 9], 3))
}

fn palettes(song: &Song) -> Pals {
    let s = seed(&song.name);
    let pick = |set: &[Pal], k: usize| set[(s + k) % set.len()];
    let mood = song_mood(song);
    let (verse, chorus, other, cool) = match mood {
        ColorMood::Mixed => mixed_palettes(song),
        ColorMood::Warm => (pick(WARM, 0), pick(WARM, 1), pick(WARM, 2), pick(WARM, 3)),
        ColorMood::Neon => (pick(NEON, 0), pick(NEON, 1), pick(NEON, 2), pick(COLD, 0)),
        ColorMood::Contrast => (pick(COLD, 0), pick(WARM, 1), pick(NEON, 2), pick(COLD, 3)),
        ColorMood::Cold | ColorMood::Auto => (pick(COLD, 0), pick(COLD, 1), pick(COLD, 2), pick(COLD, 3)),
    };
    let front = if matches!(mood, ColorMood::Cold | ColorMood::Neon) { NEUTRAL_WHITE } else { WARM_WHITE };
    // red and blue beams together in the energetic parts of a rock song (not when the song
    // keeps one family of tones)
    let rock = song.analysis.as_ref().map(|a| a.character.starts_with("Rock")).unwrap_or(false);
    let red_blue = rock && matches!(mood, ColorMood::Mixed | ColorMood::Contrast);
    Pals { cool, verse, chorus, other, front, red_blue }
}

fn look(intensity: f32, colors: Vec<[u8; 3]>, effect: Effect, rate: f32) -> GroupLook {
    GroupLook { intensity, colors, effect, rate, ..GroupLook::default() }
}

fn moving(intensity: f32, colors: Vec<[u8; 3]>, mv: Movement, size: f32, rate: f32, tilt: f32) -> GroupLook {
    GroupLook { intensity, colors, movement: mv, move_size: size, move_rate: rate, tilt, ..GroupLook::default() }
}

/// How bright the lights that are on are in a section: full, except in the calm parts (a
/// quiet intro, a break, a soft verse), where they are softer. Never "a chorus at 70%".
pub fn section_level(kind: SectionKind, i: f32) -> f32 {
    let quiet_kind = matches!(kind, SectionKind::Intro | SectionKind::Outro | SectionKind::Break);
    if i < 0.2 {
        0.5
    } else if i < 0.35 || (quiet_kind && i < 0.6) {
        0.75
    } else {
        1.0
    }
}

/// The look of every group for a section kind / intensity. `var` gives variations.
pub fn section_looks(kind: SectionKind, i: f32, pals: &Pals, var: usize, dance: bool) -> Vec<GroupLook> {
    let pal = match kind {
        SectionKind::Intro | SectionKind::Outro => pals.cool,
        SectionKind::Verse => pals.verse,
        SectionKind::PreChorus => [pals.verse[0], pals.chorus[0], pals.verse[1]],
        SectionKind::Chorus => pals.chorus,
        SectionKind::Bridge | SectionKind::Solo | SectionKind::Other => pals.other,
        SectionKind::Break => [pals.verse[0], pals.verse[0], pals.verse[0]],
    };
    // energetic rock: red and blue beams together, in some of the scenes
    let energetic = !matches!(kind, SectionKind::Intro | SectionKind::Outro | SectionKind::Break) && i >= 0.6;
    let pal = if pals.red_blue && energetic && (var + kind as usize).is_multiple_of(2) { RED_BLUE } else { pal };
    let rot = |k: usize| -> Vec<[u8; 3]> {
        let mut v = pal.to_vec();
        v.rotate_left((k + var) % 3);
        v
    };
    let mut looks = vec![GroupLook::default(); GroupKind::ALL.len()];
    let lv = section_level(kind, i);

    // front wash: lights the band, mostly warm white
    let front_col = if matches!(kind, SectionKind::Chorus | SectionKind::Solo) && i > 0.6 {
        vec![lighten(pal[0], 0.55)]
    } else {
        vec![pals.front]
    };
    // front wash lights the band: always steady
    let fw = look(lv, front_col, Effect::Static, 1.0);
    looks[GroupKind::FrontWash.idx()] = fw;

    // backlight PARs: the main color. Steady by default (a rock show must not
    // look like a disco); only dance songs follow the kick drum.
    let (eff, rate) = if kind == SectionKind::Break || i < 0.25 {
        (Effect::Breath, 8.0)
    } else if dance && i >= 0.65 {
        if var.is_multiple_of(2) {
            (Effect::Kick, 1.0)
        } else {
            (Effect::Chase, 0.5)
        }
    } else if dance && i >= 0.45 {
        (Effect::Pulse, 2.0)
    } else {
        (Effect::Static, 1.0)
    };
    let mut bw = look(lv, rot(0), eff, rate);
    bw.spread = 0.6;
    looks[GroupKind::BackWash.idx()] = bw;

    // moving heads
    let (mv, size, mrate, tilt) = if kind == SectionKind::Break {
        (Movement::Still, 0.0, 8.0, 8.0)
    } else if i < 0.25 {
        (Movement::Circle, 0.25, 16.0, 30.0)
    } else if i < 0.45 {
        (Movement::Figure8, 0.35, 8.0, 32.0)
    } else if i < 0.65 {
        (if var.is_multiple_of(2) { Movement::PanSweep } else { Movement::Fan }, 0.5, 4.0, 35.0)
    } else if i < 0.8 {
        (Movement::Circle, 0.7, 2.0, 38.0)
    } else if var.is_multiple_of(2) {
        (Movement::Ballyhoo, 0.8, 2.0, 40.0)
    } else {
        (Movement::Crowd, 0.6, 2.0, 70.0)
    };
    let head_int = lv;
    let mut hf = moving(head_int, rot(1), mv, size, mrate, tilt);
    hf.spread = 0.5;
    let mut hb = moving(head_int, rot(2), mv, size, mrate, tilt + 5.0);
    hb.spread = 0.25;
    // symmetric look (left side mirrors the right) on most moving looks
    let mirror = matches!(mv, Movement::Circle | Movement::Figure8 | Movement::PanSweep | Movement::Ballyhoo) && var % 3 != 2;
    for h in [&mut hf, &mut hb] {
        h.mirror = mirror;
        if mirror {
            h.spread = 0.0;
        }
    }
    if kind == SectionKind::Chorus && i > 0.7 {
        hb.colors = vec![[255, 255, 255], pal[0]];
    }
    looks[GroupKind::HeadsFront.idx()] = hf;
    looks[GroupKind::HeadsBack.idx()] = hb;

    // blinders & strobes are used through hits
    looks[GroupKind::Blinders.idx()] = look(0.0, vec![[255, 210, 140]], Effect::Static, 1.0);
    looks[GroupKind::Strobes.idx()] = look(0.0, vec![[255, 255, 255]], Effect::Static, 1.0);

    // LED bars
    let bars = if dance && i > 0.5 {
        look(lv, rot(1), Effect::Chase, 0.5)
    } else if i > 0.5 {
        look(lv, rot(1), Effect::Static, 1.0)
    } else {
        look(lv, rot(1), Effect::Breath, 8.0)
    };
    looks[GroupKind::Bars.idx()] = bars;
    looks[GroupKind::Extra.idx()] = look(lv, rot(0), Effect::Static, 1.0);

    // calm parts: a lighter picture. The front wash (the band must be seen) and the
    // backlight (the colour of the scene) stay; some of the other groups are off, which
    // ones changing from one variation to the next.
    if lv < 1.0 {
        let mut off = |g: GroupKind| looks[g.idx()].intensity = 0.0;
        if kind == SectionKind::Break || lv <= 0.5 {
            // almost still: at most one group of moving heads
            off(GroupKind::HeadsFront);
            if kind == SectionKind::Break || var.is_multiple_of(2) {
                off(GroupKind::HeadsBack);
            }
            off(GroupKind::Bars);
            off(GroupKind::Extra);
        } else {
            match var % 3 {
                0 => off(GroupKind::HeadsFront),
                1 => off(GroupKind::HeadsBack),
                _ => {}
            }
            if var.is_multiple_of(2) {
                off(GroupKind::Bars);
            }
        }
    }
    looks
}

/// Groups that a calm scene may leave dark (never the front wash or the backlight).
fn optional_in_calm(kind: GroupKind) -> bool {
    matches!(kind, GroupKind::HeadsFront | GroupKind::HeadsBack | GroupKind::Bars | GroupKind::Extra)
}

/// The groups of the rig as the generators see them: the kind of every group
/// id and a variation number for the 2nd, 3rd… used group of the same kind.
pub struct Layout {
    pub slots: usize,
    groups: Vec<(u32, GroupKind, usize)>,
    /// Colour wheel of the lights of a group whose colour comes from a wheel (spots): the
    /// only colours they can show.
    wheels: std::collections::HashMap<u32, Vec<ColorSlot>>,
}

impl Layout {
    pub fn of(p: &Project, catalog: &[FixtureDef]) -> Layout {
        let mut wheels = std::collections::HashMap::new();
        let mut seen: std::collections::HashMap<GroupKind, usize> = Default::default();
        let mut groups = vec![];
        for g in &p.groups {
            let var = if p.fixtures.iter().any(|f| f.group == g.id) {
                let n = seen.entry(g.kind).or_insert(0);
                *n += 1;
                *n - 1
            } else {
                0
            };
            groups.push((g.id, g.kind, var));
            let wheel = p.fixtures.iter().filter(|f| f.group == g.id).filter_map(|f| p.def(catalog, &f.def_id)).find(|d| !d.color_wheel.is_empty() && !d.has_rgb());
            if let Some(d) = wheel {
                wheels.insert(g.id, d.color_wheel.clone());
            }
        }
        Layout { slots: p.look_slots(), groups, wheels }
    }
    /// From one look per kind (`section_looks`) to one look per group. `salt` makes the
    /// random choices (gobos, how the colours go to the lights) differ from scene to scene.
    pub fn looks(&self, by_kind: &[GroupLook], salt: u64, pals: &Pals) -> Vec<GroupLook> {
        let mut out = vec![GroupLook::default(); self.slots];
        for (id, kind, var) in &self.groups {
            if let (Some(slot), Some(l)) = (out.get_mut(*id as usize), by_kind.get(kind.idx())) {
                *slot = vary(l, *var);
                // a calm scene with two groups of the same kind (e.g. wash and spot heads at
                // the back): sometimes only the first one is on
                let calm = l.intensity > 0.0 && l.intensity < 1.0;
                if calm && *var > 0 && optional_in_calm(*kind) && rnd(salt, *id as u64 + 1000) % 2 == 1 {
                    slot.intensity = 0.0;
                }
            }
        }
        self.finish(&mut out, salt, true);
        self.contrast(&mut out, by_kind, salt, &pals.pool());
        out
    }

    /// The 2nd, 3rd… group of moving heads of the same kind (e.g. spots next to washes at the
    /// back) takes a colour clearly different from the first group, so the two stand apart;
    /// a calm scene sometimes keeps them alike.
    fn contrast(&self, looks: &mut [GroupLook], by_kind: &[GroupLook], salt: u64, pool: &[[u8; 3]]) {
        for (id, kind, var) in &self.groups {
            if *var == 0 || !matches!(kind, GroupKind::HeadsFront | GroupKind::HeadsBack) {
                continue;
            }
            let calm = by_kind.get(kind.idx()).map(|l| l.intensity < 1.0).unwrap_or(false);
            if calm && rnd(salt, *id as u64 + 2000).is_multiple_of(2) {
                continue;
            }
            // the colours already on the groups before it
            let before: Vec<[u8; 3]> = self
                .groups
                .iter()
                .filter(|(g, k, v)| k == kind && v < var && looks.get(*g as usize).map(|l| l.intensity > 0.0).unwrap_or(false))
                .filter_map(|(g, ..)| looks.get(*g as usize)?.colors.first().copied())
                .collect();
            if before.is_empty() {
                continue;
            }
            let wheel = self.wheels.get(id);
            // how far it is from the colours before it; a colour the wheel of the spots cannot
            // really show (it would snap to another one) counts less
            let cands: Vec<([u8; 3], f32)> = pool
                .iter()
                .map(|&c| {
                    let shown = wheel.map(|w| crate::engine::snap_to_wheel(w, c)).unwrap_or(c);
                    let far = before.iter().map(|&b| colour_distance(b, shown)).fold(f32::MAX, f32::min);
                    (shown, far - colour_distance(c, shown) * 0.6)
                })
                .collect();
            let best = cands.iter().map(|c| c.1).fold(0.0, f32::max);
            // one of the most different colours, not always the same one
            let good: Vec<[u8; 3]> = cands.iter().filter(|c| c.1 >= best * 0.75 && c.1 > 0.0).map(|c| c.0).collect();
            if let (Some(l), false) = (looks.get_mut(*id as usize), good.is_empty()) {
                l.colors = vec![good[(rnd(salt, *id as u64 + 3000) % good.len() as u64) as usize]];
            }
        }
    }

    /// What every generated scene gets, by the rules or by Claude:
    /// - moving heads: all the lights of a group have the same colour (a gobo or a colour wheel
    ///   must not differ between two spots), and a random still gobo, or none (open beam);
    /// - with `spread` (rules): the colours of the other groups go to the lights all the same,
    ///   alternated or outer / inner, never one half of the stage against the other.
    pub fn finish(&self, looks: &mut [GroupLook], salt: u64, spread: bool) {
        for (id, kind, _) in &self.groups {
            let Some(l) = looks.get_mut(*id as usize) else { continue };
            let r = rnd(salt, *id as u64);
            // spots only have the colours of their wheel (a free colour would snap to the nearest anyway)
            if let Some(w) = self.wheels.get(id) {
                for c in l.colors.iter_mut() {
                    *c = crate::engine::snap_to_wheel(w, *c);
                }
                l.colors.dedup();
            }
            match kind {
                GroupKind::HeadsFront | GroupKind::HeadsBack => {
                    l.color_spread = ColorSpread::Same;
                    l.colors.truncate(1);
                    if l.gobo.is_none() {
                        l.gobo = Some((r >> 8) as u32);
                    }
                }
                GroupKind::Blinders | GroupKind::Strobes => {}
                _ if spread && l.colors.len() > 1 => {
                    // half of the scenes: all the same
                    (l.color_spread, l.colors) = match r % 4 {
                        0 | 1 => (ColorSpread::Same, l.colors[..1].to_vec()),
                        2 => (ColorSpread::Mirror, l.colors[..2].to_vec()),
                        _ => (ColorSpread::Alternate, l.colors[..2].to_vec()),
                    };
                }
                _ => {}
            }
        }
    }
    fn kind_of(&self, id: u32) -> Option<GroupKind> {
        self.groups.iter().find(|g| g.0 == id).map(|g| g.1)
    }
}

/// Another group of the same kind: the colours of the palette in another
/// order and, every other group, a matching but different movement.
pub(crate) fn vary(l: &GroupLook, var: usize) -> GroupLook {
    let mut l = l.clone();
    if var == 0 {
        return l;
    }
    if l.colors.len() > 1 {
        let n = l.colors.len();
        l.colors.rotate_left(var % n);
    }
    if var % 2 == 1 {
        l.movement = match l.movement {
            Movement::Circle => Movement::Figure8,
            Movement::Figure8 => Movement::Circle,
            Movement::PanSweep => Movement::Fan,
            Movement::Fan => Movement::PanSweep,
            Movement::Ballyhoo => Movement::Circle,
            m => m,
        };
        if l.movement != Movement::Crowd {
            l.tilt += 6.0;
        }
        l.spread = (l.spread + 0.25).min(1.0);
    }
    l
}

/// The looks of one new scene at time t, made by the rules for the part of the song there
/// (a variation chosen by `salt`).
pub fn scene_looks(song: &Song, layout: &Layout, t: f64, salt: u64) -> Vec<GroupLook> {
    let pals = palettes(song);
    let (kind, i) = song.section_at(t).map(|k| (song.sections[k].kind, song.sections[k].intensity)).unwrap_or((SectionKind::Verse, 0.7));
    let dance = song.analysis.as_ref().map(|a| a.character.starts_with("Dance")).unwrap_or(false);
    layout.looks(&section_looks(kind, i, &pals, (salt % 6) as usize, dance), rnd(salt, 99), &pals)
}

/// A standard scene of the web app as a song of one scene, for any song: the one edited in
/// the settings of the project, or else `standard_cue`.
pub fn standard_song(p: &Project, catalog: &[FixtureDef], fast: bool) -> Song {
    let edited = if fast { &p.settings.standard_fast } else { &p.settings.standard_slow };
    let mut cue = edited.clone().unwrap_or_else(|| standard_cue(p, catalog, fast, 0));
    // one scene that lasts as long as it is on
    (cue.time, cue.fade, cue.fade_out, cue.dark) = (0.0, 0.0, 0.0, false);
    cue.fix(p.look_slots());
    let mut song = Song::new(&cue.name, 0);
    song.cues.push(cue);
    song
}

/// A standard scene made by the rules: `fast` an energetic chorus in warm colours with the
/// heads moving wide, otherwise a calm verse in cold colours with slow movements. Always the
/// same for the same rig and `salt` (0: the one used until it is edited; others: variations).
pub fn standard_cue(p: &Project, catalog: &[FixtureDef], fast: bool, salt: u64) -> Cue {
    let name = if fast { crate::i18n::ts("Standard veloce") } else { crate::i18n::ts("Standard lenta") };
    let mut song = Song::new(name, 0);
    song.mood = if fast { ColorMood::Warm } else { ColorMood::Cold };
    let pals = palettes(&song);
    // (part, intensity, variation): the slow one keeps both groups of heads on
    let (kind, i, var) = if fast { (SectionKind::Chorus, 0.85, 0) } else { (SectionKind::Verse, 0.4, 2) };
    let var = if salt == 0 { var } else { (rnd(salt, 5) % 6) as usize };
    let mut cue = Cue::blank(0.0, name);
    cue.fade = 0.0;
    cue.looks = Layout::of(p, catalog).looks(&section_looks(kind, i, &pals, var, false), if salt == 0 { 7 } else { rnd(salt, 6) }, &pals);
    cue.fix(p.look_slots());
    cue
}

/// Build the whole show (cues + hits) from the analysis with built-in rules.
/// Saved positions are never used: recalling them is up to the user.
pub fn generate(song: &Song, layout: &Layout) -> (Vec<Cue>, Vec<Hit>) {
    let Some(a) = song.analysis.as_ref() else { return (vec![], vec![]) };
    let pals = palettes(song);
    // random choices (gobos, colour spread) differ at every generation and at every scene
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let base = seed(&song.name) as u64 ^ nonce;
    let salt = |n: usize| rnd(base, n as u64 + 1);
    let dance = a.character.starts_with("Dance");
    let bar = a.bar_len();
    let mut cues = vec![];
    let mut hits = vec![];
    // what each scene is (kind of part, energy, variation, part after it): the scenes that are
    // the same thing in the song (every loud chorus, the build-up before each of them) get
    // the same look, linked
    let mut keys: Vec<Option<SceneKey>> = vec![];
    // the name of linked scenes: the one of the kind of part, without the number ("Ritornello",
    // not "Ritornello 2"), unless the part was named by hand
    let mut names: Vec<Option<String>> = vec![];
    let part_name = |s: &Section| if is_default_label(&s.label, s.kind) { s.kind.label().to_string() } else { s.label.clone() };
    let level = |i: f32| (i * 5.0).floor().clamp(0.0, 4.0) as u8;
    for (si, s) in song.sections.iter().enumerate() {
        let prev_i = if si > 0 { song.sections[si - 1].intensity } else { 0.0 };
        let calm = s.intensity < 0.35 || matches!(s.kind, SectionKind::Intro | SectionKind::Outro);
        let fade = if si == 0 {
            1.5
        } else if calm && s.intensity <= prev_i {
            1.2
        } else {
            0.05
        };
        let mut c = Cue { time: s.start, name: s.label.clone(), fade, looks: layout.looks(&section_looks(s.kind, s.intensity, &pals, 0, dance), salt(cues.len()), &pals), channels: vec![], fade_out: 0.0, dark: false, link: None };
        c.fix(layout.slots);
        cues.push(c);
        keys.push(Some((0, s.kind, level(s.intensity), 0, None)));
        names.push(Some(part_name(s)));
        // variation every 8 bars inside long sections
        let bars = ((s.end - s.start) / bar).round() as usize;
        if bars >= 16 {
            let mut k = 8;
            let mut var = 1;
            while k + 4 <= bars {
                let t = s.start + k as f64 * bar;
                let mut c = Cue {
                    time: t,
                    name: format!("{} · var {}", s.label, var),
                    fade: 0.05,
                    looks: layout.looks(&section_looks(s.kind, s.intensity, &pals, var, dance), salt(cues.len()), &pals),
                    channels: vec![],
                    fade_out: 0.0,
                    dark: false,
                    link: None,
                };
                c.fix(layout.slots);
                cues.push(c);
                keys.push(Some((1, s.kind, level(s.intensity), var, None)));
                names.push(Some(format!("{} · var {}", part_name(s), var)));
                k += 8;
                var += 1;
            }
        }
        // passage into the next part: build-up before a strong chorus, or a
        // drum roll (dense snare hits in the last bar). Only here the PARs
        // follow the drums.
        let next = song.sections.get(si + 1);
        if let Some(n) = next {
            let bpb = a.beats_per_bar.max(1) as usize;
            let in_range = |t0: f64, t1: f64| a.snares.iter().filter(|&&x| x >= t0 && x < t1).count();
            let roll = s.kind != SectionKind::Break
                && (s.end - s.start) >= bar * 2.0
                && (in_range(s.end - bar, s.end) >= bpb + 3 || in_range(s.end - bar / 2.0, s.end) >= 4);
            let build = n.kind == SectionKind::Chorus && n.intensity > 0.6 && s.kind != SectionKind::Break && (s.end - s.start) >= bar * 2.0;
            if build || roll {
                let t = s.end - bar;
                let mut looks = section_looks(s.kind, (s.intensity + 0.2).min(1.0), &pals, 1, dance);
                if roll {
                    for g in [GroupKind::BackWash, GroupKind::Bars] {
                        let l = &mut looks[g.idx()];
                        l.effect = Effect::Snare;
                        l.colors = vec![[255, 255, 255], pals.chorus[0]];
                    }
                }
                if build {
                    looks[GroupKind::HeadsFront.idx()].movement = Movement::TiltSweep;
                    looks[GroupKind::HeadsFront.idx()].move_rate = 2.0;
                    looks[GroupKind::HeadsBack.idx()].movement = Movement::TiltSweep;
                    looks[GroupKind::HeadsBack.idx()].move_rate = 2.0;
                }
                let name = if roll { crate::i18n::t(&format!("Rullata verso {}", n.label)) } else { crate::i18n::t(&format!("Salita verso {}", n.label)) };
                let mut c = Cue { time: t, name, fade: 0.05, looks: layout.looks(&looks, salt(cues.len()), &pals), channels: vec![], fade_out: 0.0, dark: false, link: None };
                c.fix(layout.slots);
                cues.push(c);
                keys.push(Some((2, s.kind, level(s.intensity), roll as usize * 2 + build as usize, Some(n.kind))));
                let to = part_name(n);
                names.push(Some(if roll { crate::i18n::t(&format!("Rullata verso {}", to)) } else { crate::i18n::t(&format!("Salita verso {}", to)) }));
                if build && n.intensity > 0.85 {
                    hits.push(Hit::new(n.start - a.spb() * 2.0, HitKind::Strobe, a.spb() * 2.0 - 0.02));
                }
            }
            // blinder punch on strong section starts
            if n.intensity > 0.6 && n.intensity > s.intensity + 0.1 {
                hits.push(Hit::new(n.start, HitKind::Blinder, 0.15));
            }
        }
    }
    link_repeats(&mut cues, &keys, &names);
    // stops and accents
    for &(t, d) in &a.stops {
        hits.push(Hit::new(t, HitKind::Blackout, (d - 0.02).max(0.05)));
    }
    // white flashes only where they belong: drum hits standing alone in the quiet...
    let final_hit = final_ringing_hit(a);
    for t in isolated_hits(a) {
        if final_hit.map(|(f, _)| (f - t).abs() < 0.5).unwrap_or(false) || hits.iter().any(|h| (h.time - t).abs() < 0.3) {
            continue;
        }
        hits.push(Hit::new(t, HitKind::Flash, 0.1));
    }
    // ...and the last hit of the song that rings on: everything lit, then a fade to black
    // as long as the ring
    if let Some((t, ring)) = final_hit {
        hits.retain(|h| (h.time - t).abs() >= 0.3);
        hits.push(Hit::new(t, HitKind::Flash, 0.15));
        let mut looks = section_looks(SectionKind::Chorus, 1.0, &pals, 0, false);
        for l in looks.iter_mut() {
            l.effect = Effect::Static;
            l.movement = Movement::Still;
        }
        looks[GroupKind::Blinders.idx()].intensity = 0.0;
        looks[GroupKind::Strobes.idx()].intensity = 0.0;
        cues.retain(|c| c.time < t - 0.05);
        let mut c = Cue { time: t, name: crate::i18n::ts("Colpo finale").to_string(), fade: 0.0, looks: layout.looks(&looks, salt(cues.len()), &pals), channels: vec![], fade_out: 0.0, dark: false, link: None };
        c.fix(layout.slots);
        cues.push(c);
        let mut end = Cue::blank(t + 0.3, crate::i18n::ts("Buio finale"));
        end.fix(layout.slots);
        end.fade = (ring - 0.3).clamp(1.0, 12.0);
        cues.push(end);
    } else {
        // fade to black at the end
        let mut end = Cue::blank((a.duration - 0.2).max(0.0), crate::i18n::ts("Buio finale"));
        end.fix(layout.slots);
        end.fade = 2.5;
        if cues.last().map(|c| c.time < end.time - 1.0).unwrap_or(true) {
            cues.push(end);
        }
    }
    tidy_links(&mut cues);
    cues.sort_by(|x, y| x.time.total_cmp(&y.time));
    hits.sort_by(|x, y| x.time.total_cmp(&y.time));
    (cues, hits)
}

/// (what made it: 0 part, 1 variation, 2 passage; kind of part; energy level; variation; next part)
type SceneKey = (u8, SectionKind, u8, usize, Option<SectionKind>);

/// The scenes with the same key become copies of the first of them, linked (with the name
/// in `names` for them all, when there is one).
fn link_repeats(cues: &mut [Cue], keys: &[Option<SceneKey>], names: &[Option<String>]) {
    let mut first: std::collections::HashMap<SceneKey, usize> = std::collections::HashMap::new();
    let mut next_link = cues.iter().filter_map(|c| c.link).max().unwrap_or(0) + 1;
    for (i, key) in keys.iter().enumerate().take(cues.len()) {
        let Some(key) = key else { continue };
        match first.get(key) {
            None => {
                first.insert(*key, i);
            }
            Some(&f) => {
                let l = match cues[f].link {
                    Some(l) => l,
                    None => {
                        next_link += 1;
                        cues[f].link = Some(next_link - 1);
                        if let Some(Some(n)) = names.get(f) {
                            cues[f].name = n.clone();
                        }
                        next_link - 1
                    }
                };
                let src = cues[f].clone();
                cues[i].take_content(&src);
                cues[i].link = Some(l);
            }
        }
    }
}

/// The loudest value of the envelope (at ENV_FPS) between two times.
fn env_max(a: &Analysis, t0: f64, t1: f64) -> f32 {
    let (i0, i1) = ((t0.max(0.0) * ENV_FPS) as usize, ((t1.max(0.0) * ENV_FPS) as usize + 1).min(a.env.len()));
    a.env.get(i0..i1).map(|w| w.iter().copied().fold(0.0, f32::max)).unwrap_or(0.0)
}
/// How loud the loud parts of the song are.
fn loud_level(a: &Analysis) -> f32 {
    let mut v: Vec<f32> = a.env.iter().copied().filter(|x| *x > 0.01).collect();
    if v.is_empty() {
        return 1.0;
    }
    v.sort_by(|x, y| x.total_cmp(y));
    v[(v.len() as f32 * 0.9) as usize].max(0.05)
}
/// The drum hits (or hits of the whole band) that stand alone: quiet before, quiet again
/// right after (e.g. hits during a stop, or one bang in a soft part).
fn isolated_hits(a: &Analysis) -> Vec<f64> {
    let loud = loud_level(a);
    let mut cand: Vec<f64> = a.kicks.iter().chain(a.snares.iter()).copied().chain(a.accents.iter().map(|x| x.0)).collect();
    cand.sort_by(|x, y| x.total_cmp(y));
    let mut out: Vec<f64> = vec![];
    for t in cand {
        if t < 1.0 || t > a.duration - 0.5 || out.last().map(|l| t - l < 0.6).unwrap_or(false) {
            continue;
        }
        let before = env_max(a, t - 0.7, t - 0.12);
        let peak = env_max(a, t - 0.05, t + 0.2);
        let after = env_max(a, t + 0.45, t + 1.0);
        let alone = !a.kicks.iter().chain(a.snares.iter()).any(|&k| (k - t).abs() > 0.08 && (k - t).abs() < 0.45);
        if peak > 0.55 * loud && before < 0.3 * loud && before < peak * 0.4 && after < 0.4 * loud && alone {
            out.push(t);
        }
    }
    out
}
/// The last hit of the song when it rings on (a final chord / cymbal left to die out): its
/// time and how long it rings.
fn final_ringing_hit(a: &Analysis) -> Option<(f64, f64)> {
    let loud = loud_level(a);
    let n = a.env.len();
    // the last loud moment
    let last = (0..n).rev().find(|&i| a.env[i] > 0.5 * loud)? as f64 / ENV_FPS;
    // the hit that started it: the last drum hit / accent before, and a loud one
    let t = a.kicks.iter().chain(a.snares.iter()).copied().chain(a.accents.iter().map(|x| x.0)).filter(|&k| k <= last + 0.1).fold(f64::NAN, f64::max);
    if t.is_nan() || env_max(a, t - 0.05, t + 0.3) < 0.5 * loud {
        return None;
    }
    // no more playing after it (a song fading out keeps playing softly)
    if a.kicks.iter().chain(a.snares.iter()).any(|&k| k > t + 0.3) {
        return None;
    }
    // and it rings for a while
    let ring_end = ((t * ENV_FPS) as usize..n).find(|&i| a.env[i] < 0.08 * loud).map(|i| i as f64 / ENV_FPS).unwrap_or(a.duration);
    let ring = ring_end - t;
    (ring >= 1.5).then_some((t, ring))
}

// ---------------------------------------------------------------- Claude Code

fn effect_names() -> Vec<String> {
    Effect::ALL.iter().map(|e| format!("{e:?}")).collect()
}
fn movement_names() -> Vec<String> {
    Movement::ALL.iter().map(|e| format!("{e:?}")).collect()
}

pub fn claude_prompt(song: &Song, project: &Project, catalog: &[FixtureDef]) -> String {
    let a = song.analysis.clone().unwrap_or_default();
    let sections: Vec<Value> = song
        .sections
        .iter()
        .map(|s| {
            json!({
                "label": s.label, "kind": format!("{:?}", s.kind),
                "start_s": (s.start * 1000.0).round() / 1000.0, "end_s": (s.end * 1000.0).round() / 1000.0,
                "start_bar": a.bar_beat(s.start), "intensity_0_1": (s.intensity * 100.0).round() / 100.0
            })
        })
        .collect();
    let mut groups = vec![];
    for g in &project.groups {
        let members: Vec<&FixtureInstance> = project.fixtures.iter().filter(|f| f.group == g.id).collect();
        // the automatic groups take their look from the others
        if members.is_empty() || g.scenes.is_auto() {
            continue;
        }
        let types: Vec<String> = members
            .iter()
            .filter_map(|f| project.def(catalog, &f.def_id))
            .map(|d| format!("{} ({})", d.kind.label(), d.capabilities()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        groups.push(json!({"key": format!("g{}", g.id), "name": g.label(), "type": format!("{:?}", g.kind), "description": g.kind.label(), "count": members.len(), "fixture_types": types}));
    }
    let keys: Vec<String> = groups.iter().filter_map(|g| g.get("key").and_then(|k| k.as_str()).map(|k| k.to_string())).collect();
    let info = json!({
        "song": song.name, "bpm": a.bpm, "beats_per_bar": a.beats_per_bar, "first_downbeat_s": a.offset, "tempo_changes": a.free_time,
        "duration_s": a.duration, "character": a.character, "sections": sections,
        "accents_s": a.accents.iter().map(|(t, s)| json!([((t*1000.0).round()/1000.0), ((s*100.0).round()/100.0)])).collect::<Vec<_>>(),
        "stops_s": a.stops.iter().map(|(t, d)| json!({"start": (t*1000.0).round()/1000.0, "duration": (d*1000.0).round()/1000.0})).collect::<Vec<_>>(),
        "isolated_drum_hits_s": isolated_hits(&a).iter().map(|t| (t * 1000.0).round() / 1000.0).collect::<Vec<_>>(),
        "final_ringing_hit": final_ringing_hit(&a).map(|(t, ring)| json!({"time_s": (t * 1000.0).round() / 1000.0, "rings_for_s": (ring * 10.0).round() / 10.0})),
        "colour_family": match song_mood(song) {
            ColorMood::Warm => "warm tones only (reds, oranges, ambers, golds) for the whole song",
            ColorMood::Cold => "cold tones only (blues, cyans, ice, violets) for the whole song",
            ColorMood::Neon => "neon tones (magenta, cyan, violet) for the whole song",
            ColorMood::Mixed => "free: different palettes for the parts (e.g. cold verses, warmer choruses); in the energetic parts of a rock song red and blue beams together work well",
            _ => "contrast: cold tones in verses and calm parts, warm tones in the choruses",
        },
        "rig_groups": groups,
    });
    format!(
        r#"You are an expert concert lighting designer programming a live rock/pop band show.
Design the light show for this song, using the audio analysis and the lighting rig below.

ANALYSIS AND RIG (JSON):
{info}

Reply with ONLY one JSON object (no prose, no code fences) with this exact shape:
{{"cues":[{{"time":0.0,"name":"Intro","fade":1.0,"looks":{{"GROUP":LOOK}}}}],"hits":[{{"time":12.34,"kind":"Blinder","duration":0.2}}]}}

- "time" in seconds from the song start; place cues on beats (beat length = 60/bpm s, first downbeat at first_downbeat_s). If "tempo_changes" is true the tempo is not steady: bpm is only an average and there is no beat grid, so place cues at the section starts, accents and stops instead (and change looks inside long sections at musically sensible times).
- Use at least one cue per section and change looks every 8 bars inside long sections; between 10 and 60 cues.
- "name": short {lang} name (e.g. {ex}).
- Optional "link": a short id (e.g. "chorus"). Cues with the same "link" are the same scene repeated in the song (e.g. every chorus): they get the looks of the first of them, and stay linked so editing one edits all. Give them the same looks; use it for parts that really repeat.
- "fade": seconds of crossfade into the cue (0.05 for punchy changes, 1-3 for calm ones). Optional "fade_out": seconds before the next cue in which this one already starts to fade into it (one smooth crossfade together with the next cue's "fade"); leave it out for changes on the beat.
- GROUP keys: only the "key" of the groups listed in rig_groups ({gk}). "type" tells what a group is for; when several groups have the same type (e.g. wash and spot moving heads both at the back), give them different but matching looks (other colours of the palette, complementary movements).
- LOOK = {{"intensity":0..1,"colors":[[r,g,b],...1-3 colors 0-255],"effect":E,"rate":beats per effect cycle (0.25-16),"movement":M,"move_size":0..1,"move_rate":beats per movement cycle (1-32),"tilt":degrees from vertical towards the audience (-30..80),"spread":0..1 phase spread between fixtures,"strobe":0..1 (0 = off),"mirror":true/false (moving heads on the left side do the movement mirrored, for symmetric looks),"color_spread":"Same"|"Alternate"|"Mirror" (how the colours go to the lights of the group from left to right: all the first colour; one after the other; symmetric with the first colour on the outer lights)}}
- E is one of {eff}; M is one of {mov} (movement only matters for moving heads).
- Blinders and Strobes should normally stay at intensity 0 in looks and fire through "hits".
- Colours must look intentional: never a different colour on the left and on the right half of a group. Use "Same" (all lights alike), or "Alternate" / "Mirror" with at most 2 colours. All the moving heads of a group must always have the same colour ("Same"). Gobos of the moving heads are chosen automatically: do not mention them.
- "hits" kinds: "Blinder" (audience blinders punch), "Strobe" (strobe burst for "duration" seconds), "Flash" (all fixtures white flash), "Blackout" (everything dark for "duration" — use for stops).
- Put a Blackout on every stop and a Blinder on the hit right after a stop; a Blinder on a chorus downbeat only when the energy really jumps. Do not overuse strobe.
- "Flash" ONLY on the times in isolated_drum_hits_s (drum hits standing alone in a quiet moment) and on final_ringing_hit if present (then light everything at full on that hit and fade to black for as long as it rings). Never a Flash on ordinary accents or during the song.
- Colours: follow colour_family for the whole song (vary the shades from part to part, but stay in that family).
- Groups of the same type (e.g. wash and spot moving heads both at the back) must have clearly different colours, so they are easy to tell apart (e.g. red and blue, blue and white, magenta and cyan); only some calm scenes may keep them alike.
- Intensity: lights that are on are at full intensity (1.0). Only calm parts (a quiet intro or outro, a break, a soft verse) may be softer (0.5-0.75); never a chorus or an energetic part below 1.0. Use round values (two decimals at most). Groups that should be dark get 0: in calm parts some non-essential groups (some moving heads, LED bars, extras) can be off for a lighter picture, but keep the front wash and the backlight on.
- Match energy: calm sections = slow breath/circles, saturated deep colors, softer intensity; big choruses = brighter colors, bigger and faster moving-head movements, white beams.
- IMPORTANT: PARs, front wash and LED bars must normally stay steady ("Static", or "Breath" in calm parts). Do NOT make them follow the kick/snare or pulse on the beat: for a rock/pop band that looks like a disco. Use "Snare", "Pulse" or "Chase" only rarely: on a real drum roll or a short transition (last bar before a new part), or for clearly dance/electronic songs.
- End with a cue that fades everything to black at the end of the song (cues may go on a little after the end of the audio).
"#,
        info = serde_json::to_string_pretty(&info).unwrap_or_default(),
        gk = keys.join(", "),
        eff = effect_names().join(", "),
        mov = movement_names().join(", "),
        lang = if crate::i18n::is_english() { "English" } else { "Italian" },
        ex = if crate::i18n::is_english() { "\"Verse 1\", \"Chorus 2 - variation\"" } else { "\"Strofa 1\", \"Ritornello 2 - variazione\"" },
    )
}

/// Run `claude -p` with the prompt on stdin. Blocking: call from a thread.
pub fn run_claude(cmd: &str, prompt: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let cmd = if cmd.trim().is_empty() { "claude" } else { cmd.trim() };
    let mut candidates = vec![cmd.to_string()];
    if cfg!(windows) && !cmd.contains('.') {
        candidates.push(format!("{cmd}.cmd"));
        candidates.push(format!("{cmd}.exe"));
    }
    let mut last_err = String::new();
    for c in candidates {
        let mut command = Command::new(&c);
        command
            .arg("-p")
            .arg("--output-format")
            .arg("text")
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        match command.spawn() {
            Ok(mut child) => {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(prompt.as_bytes());
                }
                let out = child.wait_with_output().map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                if !out.status.success() && text.trim().is_empty() {
                    return Err(format!("Claude Code ha restituito un errore: {}", String::from_utf8_lossy(&out.stderr)));
                }
                return Ok(text);
            }
            Err(e) => last_err = format!("{c}: {e}"),
        }
    }
    Err(format!("Non trovo Claude Code sul computer ({last_err}). Controlla il comando nelle Impostazioni."))
}

fn parse_effect(v: &Value) -> Option<Effect> {
    let s = v.as_str()?.to_lowercase();
    Effect::ALL.iter().copied().find(|e| format!("{e:?}").to_lowercase() == s)
}
fn parse_movement(v: &Value) -> Option<Movement> {
    let s = v.as_str()?.to_lowercase();
    Movement::ALL.iter().copied().find(|e| format!("{e:?}").to_lowercase() == s)
}

/// Two decimals: what a person would type (no 0.8944).
fn round2(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

fn parse_look(v: &Value) -> GroupLook {
    let mut l = GroupLook::default();
    let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
    if let Some(x) = f("intensity") {
        l.intensity = round2(x.clamp(0.0, 1.0));
    }
    if let Some(arr) = v.get("colors").and_then(|c| c.as_array()) {
        let cols: Vec<[u8; 3]> = arr
            .iter()
            .filter_map(|c| {
                let a = c.as_array()?;
                let g = |i: usize| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(0.0, 255.0) as u8;
                Some([g(0), g(1), g(2)])
            })
            .collect();
        if !cols.is_empty() {
            l.colors = cols;
        }
    }
    if let Some(e) = v.get("effect").and_then(parse_effect) {
        l.effect = e;
    }
    if let Some(m) = v.get("movement").and_then(parse_movement) {
        l.movement = m;
    }
    if let Some(x) = f("rate") {
        l.rate = x.clamp(0.125, 32.0);
    }
    if let Some(x) = f("move_size") {
        l.move_size = x.clamp(0.0, 1.0);
    }
    if let Some(x) = f("move_rate") {
        l.move_rate = x.clamp(0.25, 64.0);
    }
    if let Some(x) = f("tilt") {
        l.tilt = x.clamp(-90.0, 90.0);
    }
    if let Some(x) = f("spread") {
        l.spread = x.clamp(0.0, 1.0);
    }
    if let Some(x) = f("strobe") {
        l.strobe = x.clamp(0.0, 1.0);
    }
    if let Some(s) = v.get("color_spread").and_then(|x| x.as_str()) {
        l.color_spread = match s.to_lowercase().as_str() {
            "same" => ColorSpread::Same,
            "mirror" => ColorSpread::Mirror,
            _ => ColorSpread::Alternate,
        };
    }
    if let Some(m) = v.get("mirror").and_then(|x| x.as_bool()) {
        l.mirror = m;
    }
    l
}

pub fn parse_claude(text: &str, song: &Song, layout: &Layout) -> Result<(Vec<Cue>, Vec<Hit>), String> {
    let a = text.find('{').ok_or("La risposta di Claude non contiene uno show")?;
    let z = text.rfind('}').ok_or("La risposta di Claude non contiene uno show")?;
    if z < a {
        return Err("La risposta di Claude non contiene uno show".into());
    }
    let v: Value = serde_json::from_str(&text[a..=z]).map_err(|e| format!("Risposta di Claude non valida: {e}"))?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let ana = song.analysis.as_ref();
    let dur = song.duration();
    let mut cues = vec![];
    // scenes with the same "link" name are the same look, repeated (linked)
    let mut link_names: Vec<Option<String>> = vec![];
    for c in v.get("cues").and_then(|c| c.as_array()).cloned().unwrap_or_default() {
        let mut t = c.get("time").and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(0.0, dur + 30.0);
        if let Some(a) = ana {
            if t > 0.05 {
                t = a.snap(t, 1.0);
            }
        }
        let mut cue = Cue::blank(t, c.get("name").and_then(|x| x.as_str()).unwrap_or("Cue"));
        cue.fix(layout.slots);
        cue.fade = c.get("fade").and_then(|x| x.as_f64()).unwrap_or(0.3).clamp(0.0, 10.0);
        cue.fade_out = c.get("fade_out").and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(0.0, 10.0);
        if let Some(obj) = c.get("looks").and_then(|l| l.as_object()) {
            for (k, lv) in obj {
                // "g4" = group 4; a kind name ("HeadsBack") = every group of that kind
                let id = k.strip_prefix(['g', 'G']).and_then(|n| n.parse::<u32>().ok()).filter(|id| layout.kind_of(*id).is_some());
                let kind = GroupKind::ALL.iter().copied().find(|g| format!("{g:?}").eq_ignore_ascii_case(k));
                for (gid, gk, _) in &layout.groups {
                    if Some(*gid) == id || (id.is_none() && Some(*gk) == kind) {
                        if let Some(slot) = cue.looks.get_mut(*gid as usize) {
                            *slot = parse_look(lv);
                        }
                    }
                }
            }
        }
        layout.finish(&mut cue.looks, rnd(nonce, cues.len() as u64 + 1), false);
        cues.push(cue);
        link_names.push(c.get("link").and_then(|x| x.as_str()).map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()));
    }
    let names: Vec<String> = link_names.iter().flatten().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let keys: Vec<Option<SceneKey>> = link_names
        .iter()
        .map(|n| n.as_ref().and_then(|n| names.iter().position(|x| x == n)).map(|k| (3, SectionKind::Other, 0, k, None)))
        .collect();
    link_repeats(&mut cues, &keys, &[]);
    tidy_links(&mut cues);
    if cues.is_empty() {
        return Err("Claude non ha prodotto nessuna scena".into());
    }
    let mut hits = vec![];
    for h in v.get("hits").and_then(|c| c.as_array()).cloned().unwrap_or_default() {
        let t = h.get("time").and_then(|x| x.as_f64()).unwrap_or(-1.0);
        if !(0.0..=dur).contains(&t) {
            continue;
        }
        let k = h.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        let kind = if k.contains("blind") {
            HitKind::Blinder
        } else if k.contains("strob") {
            HitKind::Strobe
        } else if k.contains("black") {
            HitKind::Blackout
        } else {
            HitKind::Flash
        };
        let d = h.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.2).clamp(0.02, 8.0);
        hits.push(Hit::new(t, kind, d));
    }
    cues.sort_by(|x, y| x.time.total_cmp(&y.time));
    hits.sort_by(|x, y| x.time.total_cmp(&y.time));
    Ok((cues, hits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_are_full_except_in_calm_parts() {
        let pals = palettes(&Song::new("t", 0));
        for kind in [SectionKind::Chorus, SectionKind::Verse, SectionKind::Solo, SectionKind::PreChorus] {
            for i in [0.4f32, 0.55, 0.7, 0.8944, 1.0] {
                let looks = section_looks(kind, i, &pals, 0, false);
                for g in [GroupKind::FrontWash, GroupKind::BackWash, GroupKind::HeadsFront, GroupKind::HeadsBack, GroupKind::Bars] {
                    assert_eq!(looks[g.idx()].intensity, 1.0, "{kind:?} at {i}: {g:?}");
                }
            }
        }
        // a quiet intro and a break are softer, with round values
        assert_eq!(section_level(SectionKind::Intro, 0.3), 0.75);
        assert_eq!(section_level(SectionKind::Break, 0.15), 0.5);
        assert_eq!(section_level(SectionKind::Intro, 0.8), 1.0, "a loud intro is full");
        // calm parts leave some optional groups dark, never the front wash or the backlight,
        // and the picture changes between variations
        let mut dark = std::collections::HashSet::new();
        for (kind, i) in [(SectionKind::Intro, 0.3f32), (SectionKind::Verse, 0.25), (SectionKind::Break, 0.15), (SectionKind::Intro, 0.1)] {
            for var in 0..3 {
                let looks = section_looks(kind, i, &pals, var, false);
                assert!(looks[GroupKind::FrontWash.idx()].intensity > 0.0 && looks[GroupKind::BackWash.idx()].intensity > 0.0);
                let off: Vec<GroupKind> = GroupKind::ALL.iter().copied().filter(|g| optional_in_calm(*g) && looks[g.idx()].intensity == 0.0).collect();
                assert!(!off.is_empty(), "{kind:?} {i} var {var}: something is off");
                dark.insert(off);
            }
        }
        assert!(dark.len() > 2, "not always the same groups off: {dark:?}");
        // energetic parts: every group that has a light is on
        let looks = section_looks(SectionKind::Chorus, 0.9, &pals, 1, false);
        assert!(GroupKind::ALL.iter().filter(|g| optional_in_calm(**g)).all(|g| looks[g.idx()].intensity == 1.0));
        // what Claude sends is rounded to two decimals
        assert_eq!(parse_look(&serde_json::json!({"intensity": 0.8944})).intensity, 0.89);
    }

    #[test]
    fn repeated_parts_get_linked_scenes() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let mut s = Song::new("t", 0);
        s.analysis = Some(Analysis { bpm: 120.0, beats_per_bar: 4, duration: 100.0, ..Default::default() });
        let part = |start: f64, kind: SectionKind, intensity: f32| Section { start, end: start + 16.0, kind, label: format!("{} {}", kind.label(), (start / 32.0) as u32 + 1), intensity };
        s.sections = vec![
            part(0.0, SectionKind::Verse, 0.5),
            part(16.0, SectionKind::Chorus, 0.9),
            part(32.0, SectionKind::Verse, 0.5),
            part(48.0, SectionKind::Chorus, 0.9),
            part(64.0, SectionKind::Bridge, 0.5),
        ];
        let (cues, _) = generate(&s, &layout);
        let at = |t: f64| cues.iter().find(|c| (c.time - t).abs() < 1e-6).unwrap();
        let (c1, c2) = (at(16.0), at(48.0));
        assert!(c1.link.is_some() && c1.link == c2.link && c1.same_content(c2), "the two choruses are one scene");
        assert_eq!(c1.name, SectionKind::Chorus.label(), "one name for both, without the number");
        assert!(at(0.0).link.is_some() && at(0.0).link == at(32.0).link);
        assert_ne!(at(0.0).link, c1.link);
        assert!(at(64.0).link.is_none(), "the bridge is only once");
        // Claude can link scenes by name
        let text = r#"{"cues":[{"time":0,"name":"a","link":"ch","looks":{"g0":{"intensity":1}}},{"time":4,"name":"b"},{"time":8,"name":"c","link":"ch"}]}"#;
        let (cues, _) = parse_claude(text, &s, &layout).unwrap();
        assert!(cues[0].link.is_some() && cues[0].link == cues[2].link && cues[1].link.is_none());
        assert!(cues[0].same_content(&cues[2]));
    }

    #[test]
    fn groups_of_the_same_kind_get_different_looks() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        // the two back moving heads split into "wash" and "spot" groups of the same kind
        let back: Vec<u32> = p.fixtures.iter().filter(|f| f.group == GroupKind::HeadsBack.idx() as u32).map(|f| f.id).collect();
        let g = p.add_group("Spot dietro".into(), GroupKind::HeadsBack);
        p.fixtures.iter_mut().find(|f| f.id == back[1]).unwrap().group = g;
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let pals = Pals { cool: COLD[0], verse: WARM[1], chorus: NEON[0], other: COLD[3], front: WARM_WHITE, red_blue: false };
        let looks = layout.looks(&section_looks(SectionKind::Chorus, 0.7, &pals, 0, false), 1, &pals);
        assert_eq!(looks.len(), p.look_slots());
        let (a, b) = (&looks[GroupKind::HeadsBack.idx()], &looks[g as usize]);
        assert!(a.intensity > 0.0 && a.intensity == b.intensity);
        // (spots keep one colour of their wheel, so only the movement is sure to differ)
        assert_ne!(a.movement, b.movement);
        assert_eq!(b.position, None);
    }

    #[test]
    fn generated_scenes_have_coherent_colours_and_random_gobos() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let wheel = crate::catalog::builtin().into_iter().find(|d| d.id == "head-spot-11").unwrap().color_wheel;
        assert!(!wheel.is_empty());
        let pals = Pals { cool: COLD[0], verse: WARM[1], chorus: NEON[0], other: COLD[3], front: WARM_WHITE, red_blue: false };
        let mut gobos = std::collections::BTreeSet::new();
        let mut spreads = std::collections::HashSet::new();
        for salt in 0..40u64 {
            for (kind, i, dance) in [(SectionKind::Chorus, 0.9, false), (SectionKind::Verse, 0.3, true), (SectionKind::Break, 0.2, false)] {
                let looks = layout.looks(&section_looks(kind, i, &pals, salt as usize, dance), rnd(1, salt), &pals);
                for g in &p.groups {
                    let l = &looks[g.id as usize];
                    match g.kind {
                        // moving heads: all alike, and a gobo is always chosen
                        GroupKind::HeadsFront | GroupKind::HeadsBack => {
                            assert_eq!((l.color_spread, l.colors.len()), (ColorSpread::Same, 1));
                            // the spots only have the colours of their wheel
                            assert!(wheel.iter().any(|s| s.color == l.colors[0]), "{:?} is not on the wheel", l.colors[0]);
                            gobos.insert(l.gobo.expect("a gobo for the scene") % 7);
                        }
                        GroupKind::Blinders | GroupKind::Strobes => {}
                        // the others: never more than 2 colours unless all the lights are alike
                        _ => {
                            assert!(l.color_spread == ColorSpread::Same || l.colors.len() <= 2, "{:?}", l.colors);
                            spreads.insert(l.color_spread);
                        }
                    }
                }
            }
        }
        assert!(gobos.len() >= 5, "the gobos vary: {gobos:?}");
        assert_eq!(spreads.len(), 3, "all the colour layouts are used: {spreads:?}");
    }

    /// 56 s: loud playing with accents, a quiet bar with one drum hit alone, loud again and a
    /// last hit left to ring for about 4 s.
    fn song_with_hits() -> Song {
        let n = (56.0 * ENV_FPS) as usize;
        let env: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / ENV_FPS;
                if t < 40.0 || (44.0..50.0).contains(&t) {
                    0.8
                } else if (42.0..42.2).contains(&t) {
                    0.9
                } else if t >= 50.0 {
                    (0.9 * (1.0 - (t - 50.0) / 4.0)).max(0.0) as f32
                } else {
                    0.05
                }
            })
            .collect();
        let mut kicks: Vec<f64> = (0..80).map(|k| k as f64 * 0.5).collect();
        kicks.extend((0..=12).map(|k| 44.0 + k as f64 * 0.5));
        kicks.push(42.0);
        kicks.sort_by(|a, b| a.total_cmp(b));
        let a = Analysis { bpm: 120.0, beats_per_bar: 4, duration: 56.0, env, kicks, accents: vec![(10.0, 0.6), (20.0, 0.7), (30.0, 0.8)], character: "Pop / groove medio".into(), ..Default::default() };
        let mut s = Song::new("hits", 0);
        s.analysis = Some(a);
        s.sections = vec![
            Section { start: 0.0, end: 40.0, kind: SectionKind::Verse, label: "Strofa".into(), intensity: 0.6 },
            Section { start: 40.0, end: 44.0, kind: SectionKind::Break, label: "Break".into(), intensity: 0.15 },
            Section { start: 44.0, end: 56.0, kind: SectionKind::Chorus, label: "Ritornello".into(), intensity: 0.9 },
        ];
        s
    }

    #[test]
    fn flashes_only_on_hits_alone_and_on_the_last_ringing_hit() {
        let song = song_with_hits();
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let (cues, hits) = generate(&song, &Layout::of(&p, &crate::catalog::builtin()));
        let flashes: Vec<f64> = hits.iter().filter(|h| h.kind == HitKind::Flash).map(|h| h.time).collect();
        assert_eq!(flashes, vec![42.0, 50.0], "no flash on the accents of the loud part");
        let last = &cues[cues.len() - 2..];
        assert_eq!((last[0].time, last[0].name.as_str()), (50.0, "Colpo finale"));
        assert!(last[0].looks.iter().any(|l| l.intensity == 1.0));
        assert_eq!(last[1].name, "Buio finale");
        assert!((last[1].time + last[1].fade - 53.7).abs() < 0.2, "the fade lasts as long as the ring: {}", last[1].fade);
        // a song that fades out while still playing has no final hit
        let mut fading = song.clone();
        fading.analysis.as_mut().unwrap().kicks.extend([51.0, 52.0, 53.0]);
        assert_eq!(final_ringing_hit(fading.analysis.as_ref().unwrap()), None);
    }

    #[test]
    fn a_new_scene_from_the_rules_lights_the_rig() {
        let song = song_with_hits();
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let looks = scene_looks(&song, &layout, 10.0, 7);
        assert!(looks.iter().any(|l| l.intensity > 0.0), "some groups are on");
        // another salt, maybe another variation, but always a valid scene
        assert_eq!(scene_looks(&song, &layout, 10.0, 8).len(), looks.len());
    }

    #[test]
    fn a_song_keeps_one_family_of_colours() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let mut song = song_with_hits();
        for (mood, warm) in [(ColorMood::Warm, true), (ColorMood::Cold, false)] {
            song.mood = mood;
            let (cues, _) = generate(&song, &layout);
            for c in &cues {
                let l = &c.looks[GroupKind::BackWash.idx()];
                // (white is for every song: drum rolls, the final hit)
                for col in l.colors.iter().filter(|col| l.intensity > 0.0 && !(col[0] == col[1] && col[1] == col[2])) {
                    assert_eq!(col[0] > col[2], warm, "{mood:?}: {col:?} in «{}»", c.name);
                }
            }
        }
        // automatic: energetic rock is warm, a ballad is cold
        let mut a = song.analysis.clone().unwrap();
        a.character = "Rock / energico".into();
        assert_eq!(auto_mood(Some(&a)), ColorMood::Warm);
        a.character = "Ballad / tranquillo".into();
        assert_eq!(auto_mood(Some(&a)), ColorMood::Cold);
        assert_eq!(Song::new("x", 0).mood, ColorMood::Mixed, "mixed colours by default");
    }

    #[test]
    fn washes_and_spots_of_the_same_kind_stand_apart() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        // washes and spots at the back, as two groups of the same kind
        let back: Vec<u32> = p.fixtures.iter().filter(|f| f.group == GroupKind::HeadsBack.idx() as u32).map(|f| f.id).collect();
        let g = p.add_group("Spot dietro".into(), GroupKind::HeadsBack);
        p.fixtures.iter_mut().find(|f| f.id == back[1]).unwrap().group = g;
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let wash = GroupKind::HeadsBack.idx();
        let mut song = song_with_hits();
        for mood in ColorMood::ALL {
            for name in ["a", "b", "c", "d"] {
                song.mood = mood;
                song.name = name.into();
                let pals = palettes(&song);
                for var in 0..6 {
                    for salt in 0..5u64 {
                        let looks = layout.looks(&section_looks(SectionKind::Chorus, 0.9, &pals, var, false), rnd(7, salt), &pals);
                        let (a, b) = (looks[wash].colors[0], looks[g as usize].colors[0]);
                        assert!(colour_distance(a, b) >= 0.4, "{mood:?} {name}: {a:?} and {b:?} look alike");
                    }
                }
            }
        }
        assert!(colour_distance([255, 0, 0], [0, 40, 255]) > 0.6 && colour_distance([30, 80, 255], [0, 110, 255]) < 0.2);
    }

    #[test]
    fn energetic_rock_puts_red_and_blue_beams_together() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let mut song = song_with_hits();
        song.analysis.as_mut().unwrap().character = "Rock / energico".into();
        let has_rb = |song: &Song| {
            let (cues, _) = generate(song, &layout);
            cues.iter().any(|c| {
                let cols: Vec<[u8; 3]> = c.looks.iter().filter(|l| l.intensity > 0.0).flat_map(|l| l.colors.clone()).collect();
                cols.iter().any(|x| x[0] > 200 && x[1] < 60 && x[2] < 60) && cols.iter().any(|x| x[2] > 200 && x[0] < 60)
            })
        };
        assert!(has_rb(&song), "mixed colours: red and blue in an energetic rock scene");
        song.mood = ColorMood::Warm;
        let (cues, _) = generate(&song, &layout);
        assert!(cues.iter().all(|c| c.looks[GroupKind::BackWash.idx()].colors.iter().all(|x| x[0] >= x[2])), "warm tones stay warm");
    }
}
