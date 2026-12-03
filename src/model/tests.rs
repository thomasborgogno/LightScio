//! Tests of the data model: old files, ids, groups, channel mapping.

use super::*;

/// Two PAR lights on the default groups.
fn rig() -> (Project, Vec<FixtureDef>) {
    let mut p = Project::default();
    for (id, address) in [(1, 1), (2, 8)] {
        p.fixtures.push(FixtureInstance {
            id,
            def_id: "par-rgb-7".into(),
            name: format!("PAR {id}"),
            address,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            hanging: false,
            group: 0,
            aim_pan: 0.0,
            aim_tilt: 0.0,
            ..Default::default()
        });
    }
    (p, crate::catalog::builtin())
}

#[test]
fn old_files_keep_their_groups() {
    let json = r#"{"id":3,"def_id":"par-rgb-7","name":"x","address":1,"x":0,"y":0,"z":0,"hanging":false,"group":"HeadsBack"}"#;
    let f: FixtureInstance = serde_json::from_str(json).unwrap();
    assert_eq!(f.group, GroupKind::HeadsBack.idx() as u32);
    let back: FixtureInstance = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back.group, f.group);
    let p: Project = serde_json::from_str(r#"{"name":"x","stage":{"width":10,"depth":6,"truss_front":4,"truss_back":5},"custom_defs":[],"fixtures":[],"songs":[]}"#).unwrap();
    assert_eq!(p.groups.len(), GroupKind::ALL.len());
    assert!(p.positions.is_empty());
}

#[test]
fn channels_move_to_the_new_model() {
    let cat = crate::catalog::builtin();
    let def = |id: &str| cat.iter().find(|d| d.id == id).unwrap().clone();
    // 7-channel PAR -> 8-channel RGBW PAR: dimmer and colours keep their meaning
    let (a, b) = (def("par-rgb-7"), def("par-rgbw-8"));
    let map = channel_map(&a, &b);
    for (i, m) in map.iter().enumerate() {
        if let Some(j) = m {
            assert_eq!(a.channels[i].kind, b.channels[*j].kind);
        }
    }
    let idx = |d: &FixtureDef, k: ChannelKind| d.channels.iter().position(|c| c.kind == k);
    assert_eq!(map[idx(&a, ChannelKind::Blue).unwrap()], idx(&b, ChannelKind::Blue));
    let mut p = Project::default();
    let mut s = Song::new("t", 0);
    let mut c = Cue::blank(0.0, "a");
    c.set_channel(1, idx(&a, ChannelKind::Blue).unwrap(), Some(9));
    c.set_channel(1, 6, Some(5)); // "Velocità programmi": same name in the new model
    c.set_channel(1, 5, Some(4)); // "Modalità" (fixed value): moves by name too
    s.cues.push(c);
    p.songs.push(s);
    p.remap_fixture_channels(&[(1, a.clone())], &b);
    let ch = &p.songs[0].cues[0].channels;
    assert_eq!(ch.len(), 3);
    assert_eq!((ch[1].ch, ch[2].ch), (7, 6));
    assert_eq!(ch[0].ch as usize, idx(&b, ChannelKind::Blue).unwrap());
}

#[test]
fn ids_of_groups_and_positions_are_not_reused() {
    let mut p = Project::default();
    let a = p.add_group("A".into(), GroupKind::Extra);
    p.remove_group(a);
    let b = p.add_group("B".into(), GroupKind::Extra);
    assert_ne!(a, b);
    let x = p.new_position_id();
    p.positions.push(AimPosition { id: x, name: "x".into(), aims: vec![] });
    p.positions.clear();
    assert_ne!(p.new_position_id(), x);
}

#[test]
fn a_damaged_group_id_cannot_blow_up_the_looks() {
    let json = r#"{"id":3,"def_id":"par-rgb-7","name":"x","address":1,"x":0,"y":0,"z":0,"hanging":false,"group":4000000000}"#;
    let f: FixtureInstance = serde_json::from_str(json).unwrap();
    let mut p = Project::default();
    p.fixtures.push(f);
    p.songs.push(Song::new("s", 0));
    p.songs[0].cues.push(Cue::blank(0.0, "c"));
    p.fix();
    assert!(p.look_slots() <= MAX_GROUPS as usize);
    assert!(p.songs[0].cues[0].looks.len() <= MAX_GROUPS as usize);
    assert!(p.group(p.fixtures[0].group).is_some());
}

#[test]
fn deleting_lights_forgets_their_positions_and_channels() {
    let (mut p, _) = rig();
    let mut s = Song::new("s", 0);
    let mut c = Cue::blank(0.0, "c");
    c.set_channel(1, 0, Some(5));
    c.set_channel(2, 0, Some(6));
    s.cues.push(c);
    p.songs.push(s);
    p.positions.push(AimPosition { id: 1, name: "p".into(), aims: vec![Aim { fixture: 1, pan: 0.0, tilt: 0.0, target: None }, Aim { fixture: 2, pan: 0.0, tilt: 0.0, target: None }] });
    p.remove_fixtures(&[1].into_iter().collect());
    assert_eq!(p.songs[0].cues[0].channels.len(), 1);
    assert_eq!(p.songs[0].cues[0].channels[0].fixture, 2);
    assert_eq!(p.positions[0].aims.len(), 1);
}

#[test]
fn unanalysed_songs_have_room_for_scenes() {
    let mut s = Song::new("s", 0);
    assert!(s.duration() >= 600.0);
    s.cues.push(Cue::blank(900.0, "late"));
    assert!(s.duration() > 900.0);
}

#[test]
fn free_tempo_songs_do_not_snap() {
    let mut a = Analysis { bpm: 120.0, beats_per_bar: 4, duration: 60.0, ..Default::default() };
    assert_eq!(a.snap(10.23, 1.0), 10.0);
    a.free_time = true;
    assert_eq!(a.snap(10.23, 1.0), 10.23);
    assert_eq!(a.snap_bar(10.23), 10.23);
    // older files: steady tempo
    let old: Analysis = serde_json::from_str(r#"{"bpm":120,"offset":0,"beats_per_bar":4,"duration":60,"env":[],"kicks":[],"snares":[],"accents":[],"stops":[],"character":"","mean_intensity":0}"#).unwrap();
    assert!(!old.free_time);
}

