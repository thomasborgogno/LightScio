//! Groups whose look in the scenes is automatic (`SceneMode`): made on the fly from the
//! groups programmed in every scene. Lights added for one venue (front PARs, washes above
//! the band, LED bars at the back) so work with a show programmed without them, and follow
//! it when it is edited.

use crate::model::*;
use std::borrow::Cow;

const WARM_WHITE: [u8; 3] = [255, 214, 170];

/// The looks of a scene as the lights show them: those of the automatic groups made from
/// the programmed ones.
pub fn scene_looks<'a>(p: &Project, catalog: &[FixtureDef], cue: &'a Cue) -> Cow<'a, [GroupLook]> {
    if !p.groups.iter().any(|g| g.scenes.is_auto()) {
        return Cow::Borrowed(cue.looks.as_slice());
    }
    let src = Sources::of(p, catalog, &cue.looks);
    let mut looks = cue.looks.clone();
    for g in p.groups.iter().filter(|g| g.scenes.is_auto()) {
        if let Some(l) = looks.get_mut(g.id as usize) {
            *l = src.look(g.kind, g.scenes, moving(p, catalog, g.id));
        }
    }
    Cow::Owned(looks)
}

/// Write the automatic look of group `id` into every scene (and the edited standard scenes)
/// and make the group programmed: from there it can be changed scene by scene.
pub fn bake(p: &mut Project, catalog: &[FixtureDef], id: u32) {
    let Some(g) = p.group(id).cloned() else { return };
    if g.scenes.is_auto() {
        let pr: &Project = p;
        let mv = moving(pr, catalog, id);
        let make = |looks: &[GroupLook]| Sources::of(pr, catalog, looks).look(g.kind, g.scenes, mv);
        let songs: Vec<Vec<GroupLook>> = pr.songs.iter().map(|s| s.cues.iter().map(|c| make(&c.looks)).collect()).collect();
        let fast = pr.settings.standard_fast.as_ref().map(|c| make(&c.looks));
        let slow = pr.settings.standard_slow.as_ref().map(|c| make(&c.looks));
        for (s, made) in p.songs.iter_mut().zip(songs) {
            for (c, l) in s.cues.iter_mut().zip(made) {
                if let Some(slot) = c.looks.get_mut(id as usize) {
                    *slot = l;
                }
            }
        }
        for (cue, l) in [(&mut p.settings.standard_fast, fast), (&mut p.settings.standard_slow, slow)] {
            if let (Some(c), Some(l)) = (cue.as_mut(), l) {
                if let Some(slot) = c.looks.get_mut(id as usize) {
                    *slot = l;
                }
            }
        }
    }
    if let Some(g) = p.groups.iter_mut().find(|g| g.id == id) {
        g.scenes = SceneMode::Programmed;
    }
}

/// Some lights of the group are moving heads.
fn moving(p: &Project, catalog: &[FixtureDef], id: u32) -> bool {
    p.fixtures.iter().filter(|f| f.group == id).any(|f| p.def(catalog, &f.def_id).map(|d| d.kind.is_moving()).unwrap_or(false))
}

/// What a scene gives the automatic groups: the programmed groups that are lit in it.
struct Sources<'a> {
    /// The intensity of the scene (its brightest group).
    level: f32,
    /// Its colours, those of the washes first.
    colors: Vec<[u8; 3]>,
    /// The first lit wash (not moving, not the front): its effect is the scene's one.
    wash: Option<&'a GroupLook>,
    /// The lit groups of moving heads.
    heads: Vec<(GroupKind, &'a GroupLook)>,
}

impl<'a> Sources<'a> {
    fn of(p: &Project, catalog: &[FixtureDef], looks: &'a [GroupLook]) -> Sources<'a> {
        // (order of the colours, kind, moving, look)
        let mut lit: Vec<(u8, GroupKind, bool, &'a GroupLook)> = p
            .groups
            .iter()
            .filter(|g| !g.scenes.is_auto() && !matches!(g.kind, GroupKind::Blinders | GroupKind::Strobes))
            .filter(|g| p.fixtures.iter().any(|f| f.group == g.id))
            .filter_map(|g| {
                let l = looks.get(g.id as usize).filter(|l| l.intensity > 0.0)?;
                let mv = moving(p, catalog, g.id);
                let order = match g.kind {
                    _ if mv => 3,
                    GroupKind::FrontWash => 4,
                    GroupKind::BackWash => 0,
                    GroupKind::Bars => 1,
                    _ => 2,
                };
                Some((order, g.kind, mv, l))
            })
            .collect();
        lit.sort_by_key(|x| x.0);
        let mut colors: Vec<[u8; 3]> = vec![];
        for c in lit.iter().flat_map(|x| x.3.colors.iter()) {
            if !colors.contains(c) && colors.len() < 3 {
                colors.push(*c);
            }
        }
        Sources {
            level: lit.iter().map(|x| x.3.intensity).fold(0.0, f32::max),
            colors,
            wash: lit.iter().find(|x| !x.2 && x.1 != GroupKind::FrontWash).map(|x| x.3),
            heads: lit.iter().filter(|x| x.2).map(|x| (x.1, x.3)).collect(),
        }
    }

    /// The look of an automatic group of `kind` in this scene. A dark scene keeps the colours,
    /// so the lights do not change colour while they fade out.
    fn look(&self, kind: GroupKind, mode: SceneMode, moving: bool) -> GroupLook {
        let tone = |c: [u8; 3]| if mode == SceneMode::Matching { matching(c) } else { c };
        let mut colors: Vec<[u8; 3]> = self.colors.iter().map(|c| tone(*c)).collect();
        colors.dedup();
        if colors.is_empty() {
            colors.push(WARM_WHITE);
        }
        let mut l = if mode == SceneMode::Front {
            // the band must be seen: never too dim while the scene is lit
            GroupLook { intensity: 0.4 + 0.6 * self.level, colors: vec![WARM_WHITE], color_spread: ColorSpread::Same, ..GroupLook::default() }
        } else if moving {
            // like the heads of the scene (the same kind first), with a matching movement
            match self.heads.iter().find(|h| h.0 == kind).or(self.heads.first()) {
                Some((_, h)) => {
                    let mut l = crate::autoshow::vary(h, 1);
                    l.position = None;
                    l.colors = l.colors.iter().map(|c| tone(*c)).collect();
                    l
                }
                None => GroupLook { intensity: self.level, colors: colors[..1].to_vec(), color_spread: ColorSpread::Same, ..GroupLook::default() },
            }
        } else {
            colors.truncate(2);
            let mut l = GroupLook { intensity: self.level, color_spread: if colors.len() > 1 { ColorSpread::Alternate } else { ColorSpread::Same }, colors, ..GroupLook::default() };
            if let Some(w) = self.wash {
                (l.effect, l.rate, l.spread) = (w.effect, w.rate, w.spread);
            }
            l
        };
        if self.level <= 0.0 {
            l.intensity = 0.0;
        }
        l
    }
}

/// A colour that goes well with `c`: a near tone (40° further on the colour wheel), the
/// same brightness; a white becomes a warm amber.
pub fn matching(c: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = c.map(|x| x as f32 / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if mx <= 0.0 {
        return c;
    }
    let s = d / mx;
    if s < 0.2 {
        return [255, 150, 50].map(|x| (x as f32 * mx) as u8);
    }
    let h = if mx == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = (h + 40.0).rem_euclid(360.0);
    // back from hue, saturation, value
    let k = |n: f32| {
        let k = (n + h / 60.0).rem_euclid(6.0);
        mx - mx * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [k(5.0), k(3.0), k(1.0)].map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(id: u32, def: &str, group: u32) -> FixtureInstance {
        FixtureInstance { id, def_id: def.into(), name: format!("F{id}"), address: (id * 20) as u16, group, ..Default::default() }
    }

    fn par_def(catalog: &[FixtureDef]) -> String {
        catalog.iter().find(|d| d.kind == FixtureKind::Par && d.has_rgb()).map(|d| d.id.clone()).expect("a RGB PAR in the catalog")
    }

    fn head_def(catalog: &[FixtureDef]) -> String {
        catalog.iter().find(|d| d.kind.is_moving()).map(|d| d.id.clone()).expect("a moving head in the catalog")
    }

    /// A show programmed only on the back heads, then PARs added in front and at the back.
    fn show() -> (Project, Vec<FixtureDef>) {
        let catalog = crate::catalog::builtin();
        let mut p = Project::default();
        let heads = GroupKind::HeadsBack.idx() as u32;
        p.fixtures.push(fixture(1, &head_def(&catalog), heads));
        let mut song = Song::new("s", 0);
        let mut lit = Cue::blank(0.0, "a");
        lit.fix(p.look_slots());
        lit.looks[heads as usize] = GroupLook { intensity: 0.5, colors: vec![[255, 0, 0]], movement: Movement::Circle, ..GroupLook::default() };
        let mut off = Cue::blank(10.0, "b");
        off.fix(p.look_slots());
        song.cues = vec![lit, off];
        p.songs.push(song);
        assert!(p.settle_scene_modes().is_empty(), "the heads are lit: programmed");
        p.fixtures.push(fixture(2, &par_def(&catalog), GroupKind::FrontWash.idx() as u32));
        p.fixtures.push(fixture(3, &par_def(&catalog), GroupKind::BackWash.idx() as u32));
        (p, catalog)
    }

    #[test]
    fn lights_added_to_a_dark_group_follow_the_scenes() {
        let (mut p, catalog) = show();
        let auto = p.settle_scene_modes();
        assert_eq!(auto.len(), 2);
        assert_eq!(p.group(GroupKind::FrontWash.idx() as u32).unwrap().scenes, SceneMode::Front);
        assert_eq!(p.group(GroupKind::BackWash.idx() as u32).unwrap().scenes, SceneMode::Same);
        assert_eq!(p.group(GroupKind::HeadsBack.idx() as u32).unwrap().scenes, SceneMode::Programmed);
        assert!(p.settle_scene_modes().is_empty(), "decided once");

        let looks = scene_looks(&p, &catalog, &p.songs[0].cues[0]);
        let front = &looks[GroupKind::FrontWash.idx()];
        assert!(front.intensity >= 0.5 && front.colors == vec![WARM_WHITE]);
        let back = &looks[GroupKind::BackWash.idx()];
        assert_eq!((back.intensity, back.colors.clone()), (0.5, vec![[255, 0, 0]]));
        // the stored looks are untouched
        assert_eq!(p.songs[0].cues[0].looks[GroupKind::BackWash.idx()].intensity, 0.0);
        // a dark scene stays dark
        let looks = scene_looks(&p, &catalog, &p.songs[0].cues[1]);
        assert!(looks.iter().all(|l| l.intensity == 0.0));
    }

    #[test]
    fn the_added_lights_are_lit_on_the_output() {
        let (mut p, catalog) = show();
        let frame = |p: &Project| {
            let song = &p.songs[0];
            crate::engine::render_frame(&crate::engine::RenderInput { project: p, catalog: &catalog, song: Some(song), t: 5.0, blackout: false, identify: None, master: 1.0 }).states
        };
        assert!(frame(&p)[1..].iter().all(|s| s.dim == 0.0), "programmed and dark: off");
        p.settle_scene_modes();
        let states = frame(&p);
        assert!(states[1].dim > 0.5 && states[2].dim > 0.3, "front and back PARs on: {:?}", &states[1..]);
    }

    #[test]
    fn matching_colours_are_near_tones() {
        let (mut p, catalog) = show();
        p.settle_scene_modes();
        p.groups.iter_mut().find(|g| g.kind == GroupKind::BackWash).unwrap().scenes = SceneMode::Matching;
        let looks = scene_looks(&p, &catalog, &p.songs[0].cues[0]);
        let c = looks[GroupKind::BackWash.idx()].colors[0];
        assert_ne!(c, [255, 0, 0]);
        assert!(c[0] == 255 && c[1] > 100 && c[2] < 30, "red goes to orange: {c:?}");
        assert_eq!(matching([255, 255, 255]), [255, 150, 50]);
    }

    #[test]
    fn baking_makes_the_group_programmed_with_the_same_light() {
        let (mut p, catalog) = show();
        p.settle_scene_modes();
        let id = GroupKind::BackWash.idx() as u32;
        let before = scene_looks(&p, &catalog, &p.songs[0].cues[0]).into_owned();
        bake(&mut p, &catalog, id);
        assert_eq!(p.group(id).unwrap().scenes, SceneMode::Programmed);
        assert_eq!(p.songs[0].cues[0].looks[id as usize], before[id as usize]);
    }

    #[test]
    fn lights_there_before_the_show_is_programmed_stay_programmed() {
        let catalog = crate::catalog::builtin();
        let mut p = Project::default();
        p.fixtures.push(fixture(2, &par_def(&catalog), 0));
        // a blank scene: nothing programmed yet
        let mut song = Song::new("s", 0);
        let mut c = Cue::blank(0.0, "a");
        c.fix(p.look_slots());
        song.cues.push(c);
        p.songs.push(song);
        assert!(p.settle_scene_modes().is_empty());
        assert_eq!(p.groups[0].scenes, SceneMode::Programmed);
        assert_eq!(p.groups[1].scenes, SceneMode::Unset, "no lights: still to decide");
    }

    #[test]
    fn old_files_have_no_mode_and_saving_keeps_it_out() {
        let g: GroupDef = serde_json::from_str(r#"{"id":0,"kind":"FrontWash"}"#).unwrap();
        assert_eq!(g.scenes, SceneMode::Unset);
        assert!(!serde_json::to_string(&g).unwrap().contains("scenes"));
        let g = GroupDef { scenes: SceneMode::Matching, ..g };
        assert!(serde_json::to_string(&g).unwrap().contains("\"scenes\":\"Matching\""));
    }
}
