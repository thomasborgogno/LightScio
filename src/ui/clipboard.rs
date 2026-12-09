//! Copy / cut / paste (Ctrl+C, Ctrl+X, Ctrl+V) in every tab, and the placing of scenes and
//! hits on the timeline: a copy follows the mouse and goes where it is clicked, as long as
//! the drag says, without touching the show before and after it.
//!
//! What is copied goes to the system clipboard as text (`CLIP_MARK` + JSON), so egui sends
//! the paste event, and a copy can even go to another window of the program.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use serde::{Deserialize, Serialize};

const CLIP_MARK: &str = "LightScio-clip:";

/// This run of the program: links to the copied scenes are kept only inside it.
fn origin() -> u64 {
    static O: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *O.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1))
}

/// What was copied.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Clip {
    pub origin: u64,
    /// Song it was copied from (index).
    pub song: usize,
    /// Scenes, with the times from the start of the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Cue>,
    /// How long the scenes last together.
    #[serde(default)]
    pub len: f64,
    /// Where the copied scenes were (to link a paste to them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<f64>,
    /// Hits, with the times from the start of the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<Hit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixtures: Vec<FixtureInstance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song_copy: Option<Song>,
}

impl Clip {
    fn new() -> Clip {
        Clip { origin: origin(), ..Default::default() }
    }
    fn to_text(&self) -> String {
        format!("{CLIP_MARK}{}", serde_json::to_string(self).unwrap_or_default())
    }
    fn from_text(s: &str) -> Option<Clip> {
        serde_json::from_str(s.trim().strip_prefix(CLIP_MARK)?).ok()
    }
}

/// Scenes or hits following the mouse on the timeline, waiting for a click.
pub struct Placement {
    /// Times from the start of the block.
    pub scenes: Vec<Cue>,
    pub hits: Vec<Hit>,
    /// Length of the block when just clicked.
    pub len: f64,
    /// Where the button went down (time, x): the block starts there and the drag gives its length.
    pub press: Option<(f64, f32)>,
    /// The copies are linked to the scenes they come from.
    pub linked: bool,
    /// Song it is for (the links are of this song).
    pub song: usize,
}

impl Placement {
    pub fn name(&self) -> String {
        match (self.scenes.len(), self.hits.len()) {
            (1, _) => self.scenes[0].name.clone(),
            (0, 1) => self.hits[0].kind.label().to_string(),
            (0, n) => t(&format!("{} colpi", n)),
            (n, _) => t(&format!("{} scene", n)),
        }
    }
}

impl App {
    /// The keys of the clipboard, in the tab shown (not while typing in a text field).
    pub fn clipboard_keys(&mut self, ctx: &egui::Context) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let (copy, cut, paste, shift, dup, esc) = ctx.input(|i| {
            let mut copy = false;
            let mut cut = false;
            let mut paste = None;
            for e in &i.events {
                match e {
                    egui::Event::Copy => copy = true,
                    egui::Event::Cut => cut = true,
                    egui::Event::Paste(s) => paste = Some(s.clone()),
                    _ => {}
                }
            }
            (copy, cut, paste, i.modifiers.shift, i.modifiers.command && i.key_pressed(egui::Key::D), i.key_pressed(egui::Key::Escape))
        });
        if esc && self.tl.place.is_some() {
            self.cancel_place();
        }
        if copy || cut {
            let clip = match self.tab {
                Tab::Show => self.show_clip(),
                Tab::Rig => self.fixture_clip(),
                Tab::Songs => self.cur_song().map(|s| Clip { song_copy: Some(s.clone()), ..Clip::new() }),
                Tab::Live => None,
            };
            if let Some(clip) = clip {
                ctx.copy_text(clip.to_text());
                self.status = ts("Copiato: Ctrl+V per incollare").into();
                if cut && self.tab == Tab::Show {
                    self.cut_show();
                }
            }
        }
        if let Some(text) = paste {
            match Clip::from_text(&text) {
                Some(clip) => self.paste(clip, shift),
                None if self.tab != Tab::Live => self.status = ts("Negli appunti non c'è niente copiato da LightSciò").into(),
                None => {}
            }
        }
        if dup && self.tab == Tab::Show {
            self.duplicate_selection(shift);
        }
    }

    fn paste(&mut self, clip: Clip, linked: bool) {
        match self.tab {
            Tab::Show if !clip.scenes.is_empty() || !clip.hits.is_empty() => {
                if self.cur_song().is_none() {
                    return;
                }
                self.start_place(clip, linked);
            }
            Tab::Rig if !clip.fixtures.is_empty() => self.paste_fixtures(clip.fixtures),
            Tab::Songs if clip.song_copy.is_some() => {
                let mut s = clip.song_copy.unwrap();
                s.name = t(&format!("{} (copia)", s.name));
                s.program = (0..128u8).find(|p| !self.project.songs.iter().any(|x| x.program == *p)).unwrap_or(0);
                self.project.songs.push(s);
                let i = self.project.songs.len() - 1;
                self.select_song(i);
                self.status = ts("Brano incollato").into();
            }
            Tab::Live => {}
            _ => self.status = ts("Quello che hai copiato non si può incollare qui").into(),
        }
    }

    // ------------------------------------------------------------ show

    /// The scenes selected (one or a sequence) or the hit selected.
    fn show_clip(&self) -> Option<Clip> {
        let s = self.cur_song()?;
        let mut clip = Clip { song: self.song, ..Clip::new() };
        if let Some((true, a, b)) = self.sel_bounds() {
            let idx: Vec<usize> = (a..=b.min(s.cues.len().saturating_sub(1))).collect();
            let bar = s.analysis.as_ref().map(|a| a.bar_len()).unwrap_or(2.0);
            let (scenes, len) = s.scene_block(&idx, bar * 4.0)?;
            clip.from = idx.iter().map(|&i| s.cues[i].time).collect();
            clip.scenes = scenes;
            clip.len = len;
        } else if let Sel::Hit(i) = self.sel {
            let mut h = s.hits.get(i)?.clone();
            h.time = 0.0;
            clip.hits = vec![h];
        } else {
            return None;
        }
        Some(clip)
    }

    fn cut_show(&mut self) {
        match (self.sel_bounds(), self.sel) {
            (Some((true, a, b)), _) => {
                self.push_undo();
                if let Some(s) = self.cur_song_mut() {
                    let b = b.min(s.cues.len().saturating_sub(1));
                    if a <= b {
                        s.cues.drain(a..=b);
                    }
                    s.tidy_links();
                }
                self.sel = Sel::None;
                self.tl.range = None;
            }
            (_, Sel::Hit(i)) => self.delete_hit(i),
            _ => {}
        }
    }

    /// "Duplica" (Ctrl+D): the selected scenes or hit follow the mouse, to be put where wanted.
    pub fn duplicate_selection(&mut self, linked: bool) {
        if let Some(clip) = self.show_clip() {
            self.start_place(clip, linked);
        }
    }

    /// The copy follows the mouse on the timeline until a click puts it down.
    fn start_place(&mut self, clip: Clip, linked: bool) {
        let same_song = clip.origin == origin() && clip.song == self.song;
        let mut scenes = clip.scenes;
        let mut missed = false;
        if let Some(s) = self.project.songs.get_mut(self.song) {
            for (k, c) in scenes.iter_mut().enumerate() {
                c.link = None;
                if !linked {
                    continue;
                }
                // linked to the scene it was copied from, if it is still there as it was
                let src = clip.from.get(k).filter(|_| same_song).and_then(|t| s.cues.iter().position(|x| (x.time - t).abs() < 1e-4 && x.same_content(c)));
                match src {
                    Some(j) => c.link = Some(s.ensure_link(j)),
                    None => missed = true,
                }
            }
        }
        self.status = if missed {
            ts("Le copie collegate si fanno solo nello stesso brano, dalle scene ancora com'erano: questa copia è indipendente").into()
        } else if scenes.is_empty() {
            ts("Clic sulla corsia dei colpi per mettere la copia · Esc o tasto destro per annullare").into()
        } else {
            ts("Clic sulla timeline per mettere la copia (trascina per sceglierne la durata) · Esc o tasto destro per annullare").into()
        };
        let linked = linked && !missed && !scenes.is_empty();
        self.tl.place = Some(Placement { scenes, hits: clip.hits, len: clip.len.max(0.05), press: None, linked, song: self.song });
    }

    pub fn cancel_place(&mut self) {
        self.tl.place = None;
        if let Some(s) = self.cur_song_mut() {
            s.tidy_links();
        }
        self.status = ts("Copia annullata").into();
    }

    /// Put the block being placed at time t, lasting `len` seconds.
    pub fn drop_place(&mut self, t: f64, len: f64) {
        let Some(mut pl) = self.tl.place.take() else { return };
        if pl.song != self.song {
            // another song now: its links mean nothing here
            pl.scenes.iter_mut().for_each(|c| c.link = None);
            pl.linked = false;
        }
        self.push_undo();
        let slots = self.project.look_slots();
        let Some(s) = self.cur_song_mut() else { return };
        if !pl.scenes.is_empty() {
            let mut scenes = pl.scenes;
            for c in &mut scenes {
                c.fix(slots);
            }
            if let Some(j) = s.place_cues(scenes, t, len) {
                self.sel = Sel::Cue(j);
            }
            self.status = if pl.linked { ts("Copia collegata messa: le modifiche valgono per tutte le scene collegate") } else { ts("Copia messa") }.into();
        } else {
            let first = t.max(0.0);
            for mut h in pl.hits {
                h.time += first;
                s.hits.push(h);
            }
            s.hits.sort_by(|a, b| a.time.total_cmp(&b.time));
            if let Some(j) = s.hits.iter().position(|h| (h.time - first).abs() < 1e-6) {
                self.sel = Sel::Hit(j);
            }
            self.status = ts("Copia messa").into();
        }
        self.tl.range = None;
    }

    // ------------------------------------------------------------ rig

    fn fixture_clip(&self) -> Option<Clip> {
        let fixtures: Vec<FixtureInstance> = self.project.fixtures.iter().filter(|f| self.sel_set.contains(&f.id) || (self.sel_set.is_empty() && self.sel_fixture == Some(f.id))).cloned().collect();
        (!fixtures.is_empty()).then(|| Clip { fixtures, ..Clip::new() })
    }

    /// New lights like the copied ones, a metre to the right, on free DMX addresses.
    fn paste_fixtures(&mut self, fixtures: Vec<FixtureInstance>) {
        let mut new_ids = std::collections::BTreeSet::new();
        let mut unknown = 0;
        for mut nf in fixtures {
            if self.project.def(&self.catalog, &nf.def_id).is_none() {
                unknown += 1;
                continue;
            }
            nf.id = self.project.next_id;
            self.project.next_id += 1;
            nf.x += 1.0;
            nf.address = self.project.next_address(&self.catalog);
            if !self.project.groups.iter().any(|g| g.id == nf.group) {
                nf.group = 0;
            }
            new_ids.insert(nf.id);
            self.project.fixtures.push(nf);
        }
        self.status = if unknown > 0 { t(&format!("Incollati {} fari ({} di un modello che questo progetto non ha)", new_ids.len(), unknown)) } else { t(&format!("Incollati {} fari", new_ids.len())) };
        if !new_ids.is_empty() {
            self.sel_fixture = new_ids.iter().next().copied();
            self.sel_set = new_ids;
        }
    }
}
