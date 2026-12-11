//! The timeline of the Show tab: ruler, parts, scenes, hits, energy and the
//! waveforms of the tracks, with all the mouse editing.

use crate::app::*;
use crate::i18n::ts;
use crate::model::*;
use crate::ui::c32;
use crate::ui::lanes::{self, role_color, Lane};
use egui::{pos2, vec2, Color32, Rect, RichText, Sense, Stroke, StrokeKind};

enum Act {
    Seek(f64),
    Select(Sel),
    StartDrag(TlDrag, f64),
    TrackZoom(f32),
    DragTo(f64),
    EndDrag,
    AddCue(f64),
    AddHit(f64),
    DelHit(usize),
    View(f64, f32),
    /// Placing a copy: the button went down here (time, x).
    PlacePress(f64, f32),
    /// Placing a copy: put it here (start, length).
    Place(f64, f64),
    CancelPlace,
}

impl App {
    /// The two zooms of the timeline (in the status bar, bottom right).
    pub fn zoom_controls(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Slider::new(&mut self.project.view.track_h, 8.0..=160.0).show_value(false))
            .on_hover_text(ts("Altezza delle tracce (anche Alt + rotellina sulla timeline)"));
        ui.label(ts("Zoom ↕ tracce"));
        ui.add(egui::Slider::new(&mut self.tl.pps, 3.0..=250.0).logarithmic(true).show_value(false)).on_hover_text(ts("Zoom orizzontale (anche Ctrl + rotellina)"));
        ui.label(ts("Zoom ↔"));
    }

    /// "✚ Scena": a new scene at the playhead, all off.
    fn new_scene_button(&mut self, ui: &mut egui::Ui) {
        let has_song = self.cur_song().is_some();
        if ui.add_enabled(has_song, egui::Button::new(ts("✚ Scena"))).on_hover_text(ts("Nuova scena al punto di ascolto, con tutto spento")).clicked() {
            let t = self.now();
            let t = match self.cur_song().and_then(|s| s.analysis.as_ref()) {
                Some(a) if self.tl.snap && !a.free_time => a.snap(t, 1.0),
                _ => t,
            };
            self.new_scene(t, false);
        }
    }

    /// Add a scene at time t and select it: a copy of the scene playing there, or all off.
    pub fn new_scene(&mut self, t: f64, copy: bool) {
        self.push_undo();
        let slots = self.project.look_slots();
        let Some(s) = self.cur_song_mut() else { return };
        let prev = copy.then(|| s.cues.iter().rev().find(|c| c.time <= t).cloned()).flatten();
        let mut c = match prev {
            Some(mut c) => {
                c.fade_out = 0.0;
                c
            }
            None => {
                let mut c = Cue::blank(t, "");
                c.fade = 0.05;
                c
            }
        };
        c.fix(slots);
        c.time = t;
        c.name = crate::i18n::t(&format!("Scena {}", s.cues.len() + 1));
        let name = c.name.clone();
        s.cues.push(c);
        s.cues.sort_by(|a, b| a.time.total_cmp(&b.time));
        let j = s.cues.iter().position(|c| c.time == t && c.name == name).unwrap_or(0);
        self.sel = Sel::Cue(j);
        self.tl.range = None;
    }

    /// The parts or the scenes selected (one, or a sequence with Shift+click): their kind
    /// (true = scenes) and first / last index.
    pub fn sel_bounds(&self) -> Option<(bool, usize, usize)> {
        let (cues, a) = match self.sel {
            Sel::Section(i) => (false, i),
            Sel::Cue(i) => (true, i),
            _ => return None,
        };
        let b = match self.tl.range {
            Some((anchor, b)) if anchor == self.sel => b,
            _ => a,
        };
        Some((cues, a.min(b), a.max(b)))
    }

    /// The time span of the selected parts / scenes: (from, to, what).
    pub fn selected_span(&self) -> Option<(f64, f64, String)> {
        let (cues, a, b) = self.sel_bounds()?;
        let s = self.cur_song()?;
        let name = |x: &str, y: &str| if a == b { x.to_string() } else { format!("{x} → {y}") };
        if cues {
            let (c0, c1) = (s.cues.get(a)?, s.cues.get(b)?);
            let end = s.cues.get(b + 1).map(|n| n.time).unwrap_or_else(|| s.show_end());
            Some((c0.time, end.max(c0.time + 0.1), name(&c0.name, &c1.name)))
        } else {
            let (s0, s1) = (s.sections.get(a)?, s.sections.get(b)?);
            Some((s0.start, s1.end.max(s0.start + 0.1), name(&s0.label, &s1.label)))
        }
    }

    pub fn timeline_controls(&mut self, ui: &mut egui::Ui) {
        if let Some(pl) = &self.tl.place {
            let what = pl.name();
            let linked = pl.linked;
            let scenes = !pl.scenes.is_empty();
            let mut cancel = false;
            ui.horizontal(|ui| {
                let msg = match (scenes, linked) {
                    (true, true) => crate::i18n::t(&format!("🔗 Copia collegata di «{}»: clic sulla timeline per metterla, trascina per sceglierne la durata. Le scene prima e dopo restano com'erano.", what)),
                    (true, false) => crate::i18n::t(&format!("⧉ Copia di «{}»: clic sulla timeline per metterla, trascina per sceglierne la durata. Le scene prima e dopo restano com'erano.", what)),
                    _ => crate::i18n::t(&format!("⧉ Copia di «{}»: clic sulla corsia dei colpi per metterla.", what)),
                };
                ui.label(RichText::new(msg).strong().color(Color32::from_rgb(255, 210, 0)));
                cancel = ui.button(ts("Annulla (Esc)")).clicked();
            });
            if cancel {
                self.cancel_place();
            }
        }
        ui.horizontal(|ui| {
            self.new_scene_button(ui);
            ui.separator();
            let si = self.song;
            // stays open while ticking the tracks (closes clicking outside)
            let keep_open = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            let mut mute_changed = false;
            egui::containers::menu::MenuButton::new(ts("👁 Tracce")).config(keep_open).ui(ui, |ui| {
                ui.label(RichText::new(ts("Cosa mostrare (vale per tutto il progetto)")).strong());
                ui.checkbox(&mut self.project.view.show_energy, ts("Energia"));
                if let Some(s) = self.project.songs.get_mut(si) {
                    for t in s.tracks.iter_mut() {
                        ui.horizontal(|ui| {
                            mute_changed |= lanes::track_toggles(ui, t);
                            ui.label(RichText::new(&t.name).color(role_color(t.role)));
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(ts("Mostra tutte")).clicked() {
                            s.tracks.iter_mut().for_each(|t| t.hidden = false);
                        }
                        if ui.button(ts("Nascondi tutte")).clicked() {
                            s.tracks.iter_mut().for_each(|t| t.hidden = true);
                        }
                    });
                }
                ui.separator();
                ui.label(RichText::new(ts("Per ridimensionare una corsia trascina la sua riga inferiore.")).size(11.0).color(Color32::GRAY));
                if ui.button(ts("Altezze predefinite")).clicked() {
                    let keep = (self.project.view.show_energy, self.project.view.stage_frac);
                    self.project.view = ViewSettings::default();
                    self.project.view.show_energy = keep.0;
                    self.project.view.stage_frac = keep.1;
                }
            });
            if mute_changed {
                self.start_remix(si);
            }
            let free = self.cur_song().and_then(|s| s.analysis.as_ref()).map(|a| a.free_time).unwrap_or(false);
            if free {
                let tip = ts("Brano a tempo libero (scheda Brani e analisi): niente griglia delle battute né aggancio");
                ui.add_enabled(false, egui::Checkbox::new(&mut false, ts("Aggancia ai battiti"))).on_disabled_hover_text(tip);
            } else {
                ui.checkbox(&mut self.tl.snap, ts("Aggancia ai battiti"));
            }
            ui.checkbox(&mut self.tl.follow, ts("Segui"));
            ui.separator();
            let txt = if self.tl.hit_mode { RichText::new(ts("✚ Modifica colpi: ATTIVA")).strong().color(Color32::from_rgb(255, 200, 90)) } else { RichText::new(ts("✚ Modifica colpi")) };
            ui.toggle_value(&mut self.tl.hit_mode, txt)
                .on_hover_text(ts("Quando è attiva: clic sulla corsia Colpi = nuovo colpo, trascina per spostare, tasto destro o Canc per eliminare"));
            ui.add_enabled_ui(self.tl.hit_mode, |ui| {
                egui::ComboBox::from_id_salt("hit_kind").selected_text(self.tl.add_hit.label()).show_ui(ui, |ui| {
                    for k in HitKind::ALL {
                        ui.selectable_value(&mut self.tl.add_hit, k, k.label());
                    }
                });
            });
        });
    }

    pub fn timeline(&mut self, ui: &mut egui::Ui, view_h: f32) {
        let sel_b = self.sel_bounds();
        let Some(song) = self.project.songs.get(self.song) else { return };
        let ana = song.analysis.clone().unwrap_or(Analysis { bpm: 120.0, beats_per_bar: 4, duration: song.duration(), ..Default::default() });
        // room after the audio (and after the last scene): scenes can go on after the end of the track
        let audio_end = song.duration();
        let dur = song.show_end() + 20.0;
        let view = self.project.view.clone();
        let visible: Vec<usize> = (0..song.tracks.len()).filter(|&i| !song.tracks[i].hidden).collect();
        let ntr = visible.len();
        let h_ruler = 18.0;
        let h_sec = view.sec_h;
        let h_cue = view.cue_h;
        let h_hit = view.hit_h;
        let h_en = if view.show_energy { view.energy_h } else { 0.0 };
        let h_tr = view.track_h;
        let total_h = h_ruler + h_sec + h_en + h_tr * ntr as f32 + h_cue + h_hit + 6.0;
        let overflow = total_h + 60.0 > view_h;
        let width = ui.available_width();
        let (resp, painter) = ui.allocate_painter(vec2(width, total_h), Sense::click_and_drag());
        let rect = resp.rect;
        let gutter = 104.0;
        let x0 = rect.left() + gutter;
        let w = (rect.width() - gutter).max(10.0);
        let pps = self.tl.pps;
        let now = self.now();
        let playing = self.is_playing();

        // view follow / clamp
        let mut start = self.tl.start;
        let view_len = w as f64 / pps as f64;
        if self.tl.follow && playing && (now > start + view_len * 0.9 || now < start) {
            start = (now - view_len * 0.1).max(0.0);
        }
        start = start.clamp(0.0, (dur - view_len * 0.5).max(0.0));
        let tx = |t: f64| x0 + ((t - start) * pps as f64) as f32;
        let xt = |x: f32| start + ((x - x0) / pps) as f64;

        // lanes
        let y_ruler = rect.top();
        let y_sec = y_ruler + h_ruler;
        let y_cue = y_sec + h_sec;
        let y_hit = y_cue + h_cue;
        let y_en = y_hit + h_hit;
        let y_tr = y_en + h_en;
        let y_end = y_tr + h_tr * ntr as f32;
        let painter = painter.with_clip_rect(rect);
        painter.rect_filled(rect, 3.0, Color32::from_rgb(14, 14, 19));
        if self.tl.hit_mode {
            painter.rect_filled(Rect::from_min_max(pos2(rect.left(), y_hit), pos2(rect.right(), y_en)), 0.0, Color32::from_rgb(45, 36, 14));
        }
        let lane_label = |y: f32, h: f32, txt: &str, col: Color32| {
            painter.text(pos2(rect.left() + 6.0, y + h / 2.0), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional((h * 0.45).clamp(9.5, 13.0)), col);
        };
        let gray = Color32::from_rgb(150, 150, 165);
        lane_label(y_sec, h_sec, ts("Parti"), gray);
        if h_en > 0.0 {
            lane_label(y_en, h_en, ts("Energia"), gray);
        }
        for (row, &ti) in visible.iter().enumerate() {
            let t = &song.tracks[ti];
            let name: String = t.name.chars().take(14).collect();
            lane_label(y_tr + h_tr * row as f32, h_tr, &name, role_color(t.role));
        }
        lane_label(y_cue, h_cue, ts("Scene (cue)"), gray);
        lane_label(y_hit, h_hit, if self.tl.hit_mode { ts("Colpi ✚") } else { ts("Colpi") }, gray);
        let content = Rect::from_min_max(pos2(x0, rect.top()), pos2(rect.right(), y_end));
        let painter_c = painter.with_clip_rect(content);
        // lane borders: drag them to resize each kind of lane
        let mut bottoms: Vec<(Lane, f32, usize)> = vec![(Lane::Sections, y_cue, 0), (Lane::Cues, y_hit, 0), (Lane::Hits, y_en, 0)];
        if h_en > 0.0 {
            bottoms.push((Lane::Energy, y_tr, 0));
        }
        for row in 0..ntr {
            bottoms.push((Lane::Track, y_tr + h_tr * (row + 1) as f32, row));
        }
        painter.line_segment([pos2(rect.left(), y_sec), pos2(rect.right(), y_sec)], Stroke::new(0.5_f32, Color32::from_rgb(40, 40, 52)));
        for (_, y, _) in &bottoms {
            painter.line_segment([pos2(rect.left(), *y), pos2(rect.right(), *y)], Stroke::new(0.6_f32, Color32::from_rgb(42, 42, 56)));
        }
        let near_bottom = |p: egui::Pos2| bottoms.iter().find(|(_, y, _)| (p.y - y).abs() < 4.0).copied();
        let mut resize_press = false;
        if let Some(p) = resp.hover_pos() {
            if near_bottom(p).is_some() || matches!(self.tl.drag, Some(TlDrag::Resize(..))) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
        }
        if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Some((lane, _, row)) = near_bottom(p) {
                    let h = *lanes::lane_height(&mut self.project.view, lane);
                    self.tl.drag = Some(TlDrag::Resize(lane, p.y, h, row));
                    resize_press = true;
                }
            }
        }
        if let Some(TlDrag::Resize(lane, y0, h0, row)) = self.tl.drag {
            if let Some(p) = resp.interact_pointer_pos() {
                let (lo, hi) = lanes::lane_limits(lane);
                let k = if lane == Lane::Track { (row + 1) as f32 } else { 1.0 };
                *lanes::lane_height(&mut self.project.view, lane) = (h0 + (p.y - y0) / k).clamp(lo, hi);
            }
        }

        // after the end of the audio: darker, with a line where it ends
        if song.analysis.is_some() {
            let xe = tx(audio_end);
            if xe < rect.right() {
                painter_c.rect_filled(Rect::from_min_max(pos2(xe.max(x0), y_ruler), pos2(rect.right(), y_end)), 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
                painter_c.line_segment([pos2(xe, y_ruler), pos2(xe, y_end)], Stroke::new(1.0_f32, Color32::from_rgb(120, 120, 140)));
                painter_c.text(pos2(xe + 4.0, y_ruler + 2.0), egui::Align2::LEFT_TOP, ts("fine audio"), egui::FontId::proportional(10.0), Color32::from_rgb(150, 150, 165));
            }
        }

        // grid
        lanes::draw_grid(&painter_c, &ana, start, view_len, pps, &tx, y_ruler + 1.0, y_ruler + 10.0, y_end);

        // the loop, on the ruler
        if let Some((a, b)) = self.loop_range {
            let r = Rect::from_min_max(pos2(tx(a).max(x0), y_ruler), pos2(tx(b).min(rect.right()), y_ruler + 4.0));
            if r.width() > 0.0 {
                painter_c.rect_filled(r, 1.0, Color32::from_rgb(90, 200, 255));
            }
        }

        // sections
        for (i, s) in song.sections.iter().enumerate() {
            let r = Rect::from_min_max(pos2(tx(s.start), y_sec + 2.0), pos2(tx(s.end), y_sec + h_sec - 2.0));
            if r.right() < x0 || r.left() > rect.right() {
                continue;
            }
            let c = s.kind.color();
            painter_c.rect_filled(r, 3.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 170));
            // intensity bar
            let ir = Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), pos2(r.left() + r.width() * s.intensity, r.bottom()));
            painter_c.rect_filled(ir, 0.0, Color32::from_rgb(255, 230, 150));
            if self.sel == Sel::Section(i) || matches!(sel_b, Some((false, a, b)) if i >= a && i <= b) {
                painter_c.rect_stroke(r, 3.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 0)), StrokeKind::Inside);
            }
            let txt = if r.width() > 120.0 { format!("{} · {}", s.label, intensity_label(s.intensity)) } else { s.label.clone() };
            let pc = painter_c.with_clip_rect(r.intersect(content));
            pc.text(pos2(r.left().max(x0) + 5.0, r.center().y - 2.0), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(12.0), Color32::WHITE);
        }

        // energy + drum hits
        if h_en > 0.0 {
            let env = &ana.env;
            let mut x = x0;
            while x < rect.right() {
                let t = xt(x);
                if t >= 0.0 && t <= dur {
                    let k = (t * ENV_FPS) as usize;
                    let v = env.get(k).copied().unwrap_or(0.0);
                    let h = v * (h_en - 6.0);
                    let col = Color32::from_rgb((60.0 + 190.0 * v) as u8, (90.0 + 60.0 * v) as u8, (200.0 - 120.0 * v) as u8);
                    painter_c.line_segment([pos2(x, y_en + h_en - 2.0), pos2(x, y_en + h_en - 2.0 - h)], Stroke::new(2.0_f32, col));
                }
                x += 2.0;
            }
            if pps > 25.0 {
                let (a, z) = (start, start + view_len);
                for &k in ana.kicks.iter().filter(|&&k| k >= a && k <= z) {
                    painter_c.line_segment([pos2(tx(k), y_en + 2.0), pos2(tx(k), y_en + 8.0)], Stroke::new(1.5_f32, Color32::from_rgb(255, 140, 60)));
                }
                for &k in ana.snares.iter().filter(|&&k| k >= a && k <= z) {
                    painter_c.line_segment([pos2(tx(k), y_en + 9.0), pos2(tx(k), y_en + 14.0)], Stroke::new(1.5_f32, Color32::from_rgb(120, 220, 255)));
                }
            }
            for &(t, _) in &ana.accents {
                let xx = tx(t);
                painter_c.add(egui::Shape::convex_polygon(
                    vec![pos2(xx - 4.0, y_en + 1.0), pos2(xx + 4.0, y_en + 1.0), pos2(xx, y_en + 8.0)],
                    Color32::from_rgb(255, 230, 120),
                    Stroke::NONE,
                ));
            }
            for &(t, d) in &ana.stops {
                let r = Rect::from_min_max(pos2(tx(t), y_en + 2.0), pos2(tx(t + d), y_en + h_en - 2.0));
                painter_c.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
            }
        }

        // audio tracks (waveforms)
        let waves = self.waves.get(&self.song);
        for (row, &ti) in visible.iter().enumerate() {
            let tr = &song.tracks[ti];
            let peaks = waves.and_then(|w| w.get(ti)).map(|v| v.as_slice());
            lanes::draw_wave(&painter_c, x0, rect.right(), &xt, dur, y_tr + h_tr * row as f32, h_tr, peaks, &tr.env, role_color(tr.role));
        }

        // cues, coloured like the main backlight group (a programmed one, not only for hits)
        let p = &self.project;
        let used = |g: &&GroupDef| {
            !g.scenes.is_auto() && !matches!(g.kind, GroupKind::Blinders | GroupKind::Strobes) && p.fixtures.iter().any(|f| f.group == g.id)
        };
        let color_group = p.groups.iter().filter(used).find(|g| g.kind == GroupKind::BackWash).or_else(|| p.groups.iter().find(used)).map(|g| g.id as usize).unwrap_or(GroupKind::BackWash.idx());
        let mut cue_boxes: Vec<(usize, Rect)> = vec![];
        let sel_link = match self.sel {
            Sel::Cue(i) => song.cues.get(i).and_then(|c| c.link),
            _ => None,
        };
        let mut link_count: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for l in song.cues.iter().filter_map(|c| c.link) {
            *link_count.entry(l).or_insert(0) += 1;
        }
        let cue_color = |c: &Cue| if c.dark { [70, 70, 80] } else { c.looks.get(color_group).and_then(|l| l.colors.first()).copied().unwrap_or([200, 200, 200]) };
        for (i, c) in song.cues.iter().enumerate() {
            let x = tx(c.time);
            let next_x = song.cues.get(i + 1).map(|n| tx(n.time)).unwrap_or(tx(dur));
            if next_x < x0 || x > rect.right() {
                continue;
            }
            let col = cue_color(c);
            let r = Rect::from_min_max(pos2(x, y_cue + 3.0), pos2(next_x.max(x + 6.0), y_cue + h_cue - 3.0));
            if c.dark {
                // no scene: dark, with a thin outline
                painter_c.rect_filled(r, 2.0, Color32::from_rgb(8, 8, 11));
                painter_c.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 70)), StrokeKind::Inside);
            } else {
                painter_c.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(col[0] / 3 + 20, col[1] / 3 + 20, col[2] / 3 + 20, 255));
            }
            painter_c.rect_filled(Rect::from_min_max(r.min, pos2(x + 4.0, r.max.y)), 1.0, c32(col));
            // fade in after the start, fade out before the next scene: light slopes
            let slope = Color32::from_rgba_unmultiplied(col[0], col[1], col[2], 110);
            if c.fade > 0.06 {
                let w = (c.fade as f32 * pps).min(r.width());
                painter_c.add(egui::Shape::convex_polygon(vec![pos2(x, r.bottom()), pos2(x + w, r.top()), pos2(x + w, r.bottom())], slope, Stroke::NONE));
            }
            if c.fade_out > 0.0 {
                let w = (c.fade_out as f32 * pps).min(r.width());
                painter_c.add(egui::Shape::convex_polygon(vec![pos2(r.right() - w, r.top()), pos2(r.right(), r.bottom()), pos2(r.right() - w, r.bottom())], slope, Stroke::NONE));
            }
            let selected = self.sel == Sel::Cue(i) || matches!(sel_b, Some((true, a, b)) if i >= a && i <= b);
            if selected {
                painter_c.rect_stroke(r, 2.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 0)), StrokeKind::Inside);
            } else if sel_link.is_some() && c.link == sel_link {
                // the scenes linked to the selected one
                painter_c.rect_stroke(r, 2.0, Stroke::new(1.5_f32, Color32::from_rgb(120, 200, 255)), StrokeKind::Inside);
            }
            painter_c.line_segment([pos2(x, y_hit), pos2(x, y_end)], Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(col[0], col[1], col[2], 70)));
            let pc = painter_c.with_clip_rect(r.intersect(content));
            let linked = c.link.is_some_and(|l| link_count.get(&l).copied().unwrap_or(0) > 1);
            let name = if linked { format!("🔗 {}", c.name) } else { c.name.clone() };
            let label = if c.dark { format!("{} {} · {}", i, name, ts("buio")) } else { format!("{} {}", i, name) };
            pc.text(pos2(x.max(x0) + 7.0, r.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.0), if c.dark { Color32::GRAY } else { Color32::WHITE });
            // the whole bar of the scene is clickable
            cue_boxes.push((i, r));
        }

        // hits
        let mut hit_boxes: Vec<(usize, Rect)> = vec![];
        for (i, h) in song.hits.iter().enumerate() {
            let x = tx(h.time);
            if x < x0 - 50.0 || x > rect.right() {
                continue;
            }
            let wpx = (h.duration as f32 * pps).max(6.0);
            let r = Rect::from_min_max(pos2(x - 3.0, y_hit + 4.0), pos2(x - 3.0 + wpx, y_hit + h_hit - 4.0));
            let c = h.kind.color();
            if h.fade_in > 0.0 || h.fade_out > 0.0 {
                // the fades as slopes: a faint box with the shape of the light on it
                painter_c.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 50));
                let fi = (h.fade_in as f32 * pps).min(r.width());
                let fo = (h.fade_out as f32 * pps).min(r.width() - fi);
                painter_c.add(egui::Shape::convex_polygon(
                    vec![pos2(r.left(), r.bottom()), pos2(r.left() + fi, r.top()), pos2(r.right() - fo, r.top()), pos2(r.right(), r.bottom())],
                    c32(c),
                    Stroke::NONE,
                ));
            } else {
                painter_c.rect_filled(r, 2.0, c32(c));
            }
            if self.sel == Sel::Hit(i) || self.tl.hit_mode {
                // the handles to stretch it, at both ends
                for xh in [r.left() + 1.0, r.right() - 1.0] {
                    painter_c.line_segment([pos2(xh, r.top() + 2.0), pos2(xh, r.bottom() - 2.0)], Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 0)));
                }
            }
            if h.kind == HitKind::Blackout {
                painter_c.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::GRAY), StrokeKind::Inside);
            }
            if self.sel == Sel::Hit(i) {
                painter_c.rect_stroke(r.expand(2.0), 2.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 0)), StrokeKind::Inside);
            }
            hit_boxes.push((i, r.expand(2.0)));
        }

        // playhead
        let px = tx(now);
        painter_c.line_segment([pos2(px, rect.top()), pos2(px, y_end)], Stroke::new(1.5_f32, Color32::from_rgb(255, 70, 70)));

        // ------------------------------------------------ interaction
        let mut acts: Vec<Act> = vec![];
        let snap_t = |t: f64, div: f64| if self.tl.snap && song.analysis.is_some() { ana.snap(t, div) } else { t.max(0.0) };
        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let placing = self.tl.place.is_some();
        let pressed = !placing && !resize_press && !matches!(self.tl.drag, Some(TlDrag::Resize(..))) && resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
        if resp.hovered() {
            let (scroll, zoom, alt, raw) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.alt, i.raw_scroll_delta));
            if alt && (raw.y.abs() + raw.x.abs()) > 0.0 {
                let d = if raw.y.abs() > raw.x.abs() { raw.y } else { raw.x };
                acts.push(Act::TrackZoom((self.project.view.track_h * (1.0 + d * 0.004)).clamp(8.0, 80.0)));
            } else if (zoom - 1.0).abs() > 1e-3 {
                if let Some(p) = pointer {
                    let anchor = xt(p.x);
                    let npps = (pps * zoom).clamp(3.0, 250.0);
                    let nstart = anchor - ((p.x - x0) / npps) as f64;
                    acts.push(Act::View(nstart.max(0.0), npps));
                }
            } else {
                // when the lanes are taller than the view, the plain wheel scrolls
                // vertically (handled by the scroll area); horizontal wheel pans
                let d = if overflow || scroll.x.abs() > scroll.y.abs() { scroll.x } else { scroll.y };
                if d.abs() > 0.0 {
                    acts.push(Act::View((start - (d / pps) as f64).max(0.0), pps));
                }
            }
        }
        let hit_mode = self.tl.hit_mode;
        let shift = ui.input(|i| i.modifiers.shift);
        // the edges of a hit (a hit selected, or in hit editing): drag them to change the length.
        // (hit, the left edge); on a short hit the nearer edge wins
        let sel_hit = match self.sel {
            Sel::Hit(i) => Some(i),
            _ => None,
        };
        let hit_edge = |p: egui::Pos2| -> Option<(usize, bool)> {
            let mut best: Option<(usize, bool, f32)> = None;
            for (i, r) in hit_boxes.iter().rev() {
                if !(hit_mode || sel_hit == Some(*i)) || p.y < r.top() || p.y > r.bottom() {
                    continue;
                }
                for (left, xe) in [(true, r.left() + 2.0), (false, r.right() - 2.0)] {
                    let d = (p.x - xe).abs();
                    if d <= 4.0 && best.map(|b| d < b.2).unwrap_or(true) {
                        best = Some((*i, left, d));
                    }
                }
            }
            best.map(|b| (b.0, b.1))
        };
        // pointer: stretch on the edges, hand on the body of a hit that can be moved
        if matches!(self.tl.drag, Some(TlDrag::HitEnd(_) | TlDrag::HitStart(_))) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if matches!(self.tl.drag, Some(TlDrag::Hit(_))) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if let Some(p) = resp.hover_pos() {
            if hit_edge(p).is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            } else if hit_boxes.iter().any(|(i, r)| (hit_mode || sel_hit == Some(*i)) && r.contains(p)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        if let Some(p) = pointer {
            let in_content = p.x >= x0;
            if pressed && in_content {
                let t = xt(p.x);
                if p.y < y_sec || p.y >= y_en {
                    acts.push(Act::Seek(t));
                    acts.push(Act::StartDrag(TlDrag::Seek, 0.0));
                } else if p.y < y_cue {
                    // section boundary?
                    let mut done = false;
                    for (i, s) in song.sections.iter().enumerate().skip(1) {
                        if !shift && (tx(s.start) - p.x).abs() < 5.0 {
                            acts.push(Act::Select(Sel::Section(i)));
                            acts.push(Act::StartDrag(TlDrag::Boundary(i), 0.0));
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        if let Some(i) = song.section_at(t) {
                            acts.push(Act::Select(Sel::Section(i)));
                        }
                    }
                } else if p.y < y_hit {
                    if let Some((i, _)) = cue_boxes.iter().rev().find(|(_, r)| r.contains(p)) {
                        acts.push(Act::Select(Sel::Cue(*i)));
                        // drag only from near the start of the scene, so clicks inside the bar just select
                        if !shift && (p.x - tx(song.cues[*i].time)).abs() < 14.0 {
                            acts.push(Act::StartDrag(TlDrag::Cue(*i), t - song.cues[*i].time));
                        }
                    }
                } else if p.y < y_en {
                    if let Some((i, left)) = hit_edge(p) {
                        acts.push(Act::Select(Sel::Hit(i)));
                        acts.push(Act::StartDrag(if left { TlDrag::HitStart(i) } else { TlDrag::HitEnd(i) }, 0.0));
                    } else if let Some((i, _)) = hit_boxes.iter().rev().find(|(_, r)| r.contains(p)) {
                        acts.push(Act::Select(Sel::Hit(*i)));
                        if hit_mode || sel_hit == Some(*i) {
                            acts.push(Act::StartDrag(TlDrag::Hit(*i), t - song.hits[*i].time));
                        }
                    }
                }
            }
            if resp.dragged() && self.tl.drag.is_some() && !matches!(self.tl.drag, Some(TlDrag::Resize(..))) {
                acts.push(Act::DragTo(xt(p.x)));
            }
            if resp.double_clicked() && !placing && in_content && p.y >= y_cue && p.y < y_hit && !cue_boxes.iter().any(|(_, r)| r.contains(p) && (p.x - r.left()).abs() < 14.0) {
                acts.push(Act::AddCue(snap_t(xt(p.x), 1.0)));
            }
            if hit_mode && !placing && resp.clicked() && in_content && p.y >= y_hit && p.y < y_en && !hit_boxes.iter().any(|(_, r)| r.contains(p)) {
                acts.push(Act::AddHit(snap_t(xt(p.x), 2.0)));
            }
            // right click removes a hit (in hit editing); scenes are removed only on purpose
            // (Delete key or the bin of the scene), never by a stray click
            if resp.secondary_clicked() && !placing && in_content && hit_mode && p.y >= y_hit && p.y < y_en {
                if let Some((i, _)) = hit_boxes.iter().rev().find(|(_, r)| r.contains(p)) {
                    acts.push(Act::DelHit(*i));
                }
            }
        }
        if resp.drag_stopped() || (self.tl.drag.is_some() && !ui.input(|i| i.pointer.primary_down())) {
            acts.push(Act::EndDrag);
        }
        // a copy following the mouse: a click puts it down, a drag gives its length
        if let Some(pl) = &self.tl.place {
            let scenes = !pl.scenes.is_empty();
            let spb = if song.analysis.is_some() { ana.spb() } else { 0.5 };
            let min_len = (pl.scenes.last().map(|c| c.time).unwrap_or(0.0) + spb).min(pl.len.max(spb));
            let (ly0, ly1) = if scenes { (y_cue, y_hit) } else { (y_hit, y_en) };
            let div = if scenes { 1.0 } else { 2.0 };
            let here = pointer.filter(|p| p.x >= x0).map(|p| (snap_t(xt(p.x), div), p.x));
            let block = match (pl.press, here) {
                (Some((a, px)), Some((tp, x))) if scenes && (x - px).abs() > 6.0 => Some((a, (tp - a).max(min_len))),
                (Some((a, _)), _) => Some((a, pl.len)),
                (None, Some((tp, _))) => Some((tp, pl.len)),
                (None, None) => None,
            };
            if let Some((a, len)) = block {
                let gold = Color32::from_rgb(255, 210, 0);
                if scenes {
                    let r = Rect::from_min_max(pos2(tx(a), ly0 + 1.0), pos2(tx(a + len).max(tx(a) + 6.0), ly1 - 1.0));
                    for (k, c) in pl.scenes.iter().enumerate().take_while(|(_, c)| c.time < len) {
                        let s1 = pl.scenes.get(k + 1).map(|n| n.time).unwrap_or(len).min(len);
                        let col = cue_color(c);
                        let rr = Rect::from_min_max(pos2(tx(a + c.time), r.top() + 2.0), pos2(tx(a + s1), r.bottom() - 2.0));
                        painter_c.rect_filled(rr, 2.0, Color32::from_rgba_unmultiplied(col[0] / 3 + 20, col[1] / 3 + 20, col[2] / 3 + 20, 220));
                        painter_c.rect_filled(Rect::from_min_max(rr.min, pos2(rr.left() + 4.0, rr.bottom())), 1.0, c32(col));
                        let pc = painter_c.with_clip_rect(rr.intersect(content));
                        pc.text(pos2(rr.left() + 7.0, rr.center().y), egui::Align2::LEFT_CENTER, &c.name, egui::FontId::proportional(11.0), Color32::WHITE);
                    }
                    painter_c.rect_stroke(r, 2.0, Stroke::new(2.0_f32, gold), StrokeKind::Outside);
                    for xx in [r.left(), r.right()] {
                        painter_c.line_segment([pos2(xx, y_sec), pos2(xx, y_end)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 210, 0, 120)));
                    }
                    let what = if ana.free_time || song.analysis.is_none() {
                        format!("{:.1} s", len)
                    } else {
                        let bars = len / ana.bar_len().max(0.01);
                        if (bars - bars.round()).abs() < 0.05 { crate::i18n::t(&format!("{} battute", bars.round())) } else { crate::i18n::t(&format!("{:.0} battiti", len / spb)) }
                    };
                    let tag = if pl.linked { format!("🔗 {what}") } else { what };
                    painter_c.text(pos2(r.right() + 4.0, r.top()), egui::Align2::LEFT_TOP, tag, egui::FontId::proportional(11.0), gold);
                } else {
                    for h in &pl.hits {
                        let x = tx(a + h.time);
                        let r = Rect::from_min_max(pos2(x - 3.0, ly0 + 4.0), pos2(x - 3.0 + (h.duration as f32 * pps).max(6.0), ly1 - 4.0));
                        let c = h.kind.color();
                        painter_c.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 160));
                        painter_c.rect_stroke(r, 2.0, Stroke::new(2.0_f32, gold), StrokeKind::Outside);
                    }
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
                }
                let down = !resize_press && resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
                if down && pl.press.is_none() {
                    if let Some((tp, x)) = here {
                        if scenes {
                            acts.push(Act::PlacePress(tp, x));
                        } else {
                            acts.push(Act::Place(tp, 0.0));
                        }
                    }
                } else if pl.press.is_some() && !ui.input(|i| i.pointer.primary_down()) {
                    acts.push(Act::Place(a, len));
                }
            }
            if resp.secondary_clicked() {
                acts.push(Act::CancelPlace);
            }
        }
        let hover_tip = pointer.filter(|p| p.x >= x0 && resp.hovered()).map(|p| (p, xt(p.x)));
        if let Some(p) = resp.hover_pos().filter(|_| !placing) {
            let near_cue = p.y >= y_cue && p.y < y_hit && cue_boxes.iter().any(|(_, r)| (p.x - r.left()).abs() < 14.0);
            let near_bound = p.y >= y_sec && p.y < y_cue && song.sections.iter().skip(1).any(|s| (tx(s.start) - p.x).abs() < 5.0);
            if near_cue || near_bound {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }

        // overview strip
        let (ov, ovp) = ui.allocate_painter(vec2(width, 10.0), Sense::click_and_drag());
        ovp.rect_filled(ov.rect, 2.0, Color32::from_rgb(30, 30, 40));
        let ow = ov.rect.width() - gutter;
        for s in &song.sections {
            let c = s.kind.color();
            let r = Rect::from_min_max(
                pos2(ov.rect.left() + gutter + (s.start / dur) as f32 * ow, ov.rect.top() + 1.0),
                pos2(ov.rect.left() + gutter + (s.end / dur) as f32 * ow, ov.rect.bottom() - 1.0),
            );
            ovp.rect_filled(r, 0.0, c32(c).gamma_multiply(0.7));
        }
        let vr = Rect::from_min_max(
            pos2(ov.rect.left() + gutter + (start / dur) as f32 * ow, ov.rect.top()),
            pos2(ov.rect.left() + gutter + (((start + view_len) / dur) as f32 * ow).min(ow), ov.rect.bottom()),
        );
        ovp.rect_stroke(vr, 1.0, Stroke::new(1.0_f32, Color32::WHITE), StrokeKind::Inside);
        if ov.dragged() || ov.clicked() {
            if let Some(p) = ov.interact_pointer_pos() {
                let t = ((p.x - ov.rect.left() - gutter) / ow) as f64 * dur;
                acts.push(Act::View((t - view_len / 2.0).max(0.0), pps));
            }
        }
        ui.label(
            RichText::new(ts("Clic: posiziona la riproduzione · clic su una scena: selezionala · Maiusc+clic: seleziona una sequenza (per il loop 🔁) · trascina l'inizio di una scena per spostarla · doppio clic: nuova scena · Ctrl+C / Ctrl+V: copia e incolla (Ctrl+Maiusc+V: collegata) · Ctrl+D: duplica · Colpi: attiva «Modifica colpi» per aggiungerli/spostarli · Ctrl+rotellina: zoom ↔ · Alt+rotellina: zoom ↕"))
                .size(10.5)
                .color(Color32::from_rgb(130, 130, 145)),
        );

        self.tl.start = start;
        if let Some((p, t)) = hover_tip {
            if p.y < y_hit + h_hit {
                let tip = if ana.free_time { fmt_time(t) } else { crate::i18n::t(&format!("{}  ·  battuta {}", fmt_time(t), ana.bar_beat(t))) };
                resp.on_hover_text_at_pointer(tip);
            }
        }
        self.apply_acts(acts, &ana, shift);
    }

    fn apply_acts(&mut self, acts: Vec<Act>, ana: &Analysis, shift: bool) {
        let snap = self.tl.snap && self.cur_song().map(|s| s.analysis.is_some()).unwrap_or(false);
        for a in acts {
            match a {
                Act::View(s, p) => {
                    self.tl.start = s;
                    self.tl.pps = p;
                }
                Act::Seek(t) => self.seek(t),
                Act::Select(s) => {
                    // Shift+click on a part / scene: the selection goes on to it
                    let same_kind = matches!((self.sel, s), (Sel::Section(_), Sel::Section(_)) | (Sel::Cue(_), Sel::Cue(_)));
                    match s {
                        Sel::Section(i) | Sel::Cue(i) if shift && same_kind => self.tl.range = Some((self.sel, i)),
                        _ => {
                            self.sel = s;
                            self.tl.range = None;
                        }
                    }
                }
                Act::TrackZoom(h) => self.project.view.track_h = h,
                Act::StartDrag(d, grab) => {
                    self.tl.grab = grab;
                    if matches!(d, TlDrag::Cue(_) | TlDrag::Hit(_) | TlDrag::HitEnd(_) | TlDrag::HitStart(_) | TlDrag::Boundary(_)) {
                        self.push_undo();
                    }
                    self.tl.drag = Some(d);
                }
                Act::DragTo(t) => {
                    let Some(d) = self.tl.drag else { continue };
                    if d == TlDrag::Seek {
                        self.seek(t);
                        continue;
                    }
                    let ana = ana.clone();
                    let grab = self.tl.grab;
                    let Some(s) = self.cur_song_mut() else { continue };
                    match d {
                        TlDrag::Cue(i) => {
                            if let Some(c) = s.cues.get_mut(i) {
                                let t = t - grab;
                                c.time = if snap { ana.snap(t, 1.0) } else { t.max(0.0) };
                            }
                        }
                        TlDrag::Hit(i) => {
                            if let Some(h) = s.hits.get_mut(i) {
                                let t = t - grab;
                                h.time = if snap { ana.snap(t, 4.0) } else { t.max(0.0) };
                            }
                        }
                        TlDrag::HitEnd(i) | TlDrag::HitStart(i) => {
                            if let Some(h) = s.hits.get_mut(i) {
                                let at = if snap { ana.snap(t, 4.0) } else { t.max(0.0) };
                                if matches!(d, TlDrag::HitEnd(_)) {
                                    h.duration = (at - h.time).max(0.02);
                                } else {
                                    // the end stays: the start moves
                                    let end = h.time + h.duration;
                                    h.time = at.min(end - 0.02).max(0.0);
                                    h.duration = end - h.time;
                                }
                                // the fades stay inside
                                if h.fade_in + h.fade_out > h.duration {
                                    let k = h.duration / (h.fade_in + h.fade_out);
                                    h.fade_in *= k;
                                    h.fade_out *= k;
                                }
                            }
                        }
                        TlDrag::Boundary(i) => {
                            if i >= 1 && i < s.sections.len() {
                                let lo = s.sections[i - 1].start + 0.5;
                                let hi = s.sections[i].end - 0.5;
                                let nt = if snap { ana.snap(t, 1.0) } else { t }.clamp(lo, hi.max(lo));
                                s.sections[i - 1].end = nt;
                                s.sections[i].start = nt;
                            }
                        }
                        TlDrag::Seek | TlDrag::Resize(..) => {}
                    }
                }
                Act::EndDrag => {
                    if let Some(d) = self.tl.drag.take() {
                        let song = self.song;
                        if let Some(s) = self.project.songs.get_mut(song) {
                            match d {
                                TlDrag::Cue(i) => {
                                    let key = s.cues.get(i).map(|c| (c.time, c.name.clone()));
                                    s.cues.sort_by(|a, b| a.time.total_cmp(&b.time));
                                    if let Some(k) = key {
                                        if let Some(j) = s.cues.iter().position(|c| c.time == k.0 && c.name == k.1) {
                                            self.sel = Sel::Cue(j);
                                        }
                                    }
                                }
                                TlDrag::Hit(i) | TlDrag::HitStart(i) => {
                                    let key = s.hits.get(i).map(|h| (h.time, h.kind));
                                    s.hits.sort_by(|a, b| a.time.total_cmp(&b.time));
                                    if let Some(k) = key {
                                        if let Some(j) = s.hits.iter().position(|h| h.time == k.0 && h.kind == k.1) {
                                            self.sel = Sel::Hit(j);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Act::AddCue(t) => self.new_scene(t, true),
                Act::AddHit(t) => {
                    self.push_undo();
                    let kind = self.tl.add_hit;
                    let spb = ana.spb();
                    let Some(s) = self.cur_song_mut() else { continue };
                    let duration = match kind {
                        HitKind::Blinder => 0.2,
                        HitKind::Flash => 0.08,
                        HitKind::Strobe => spb * 2.0,
                        HitKind::Blackout => spb,
                    };
                    s.hits.push(Hit::new(t, kind, duration));
                    s.hits.sort_by(|a, b| a.time.total_cmp(&b.time));
                    let j = s.hits.iter().position(|h| h.time == t && h.kind == kind).unwrap_or(0);
                    self.sel = Sel::Hit(j);
                }
                Act::DelHit(i) => self.delete_hit(i),
                Act::PlacePress(t, x) => {
                    if let Some(pl) = &mut self.tl.place {
                        pl.press = Some((t, x));
                    }
                }
                Act::Place(t, len) => self.drop_place(t, len),
                Act::CancelPlace => self.cancel_place(),
            }
        }
    }

}
