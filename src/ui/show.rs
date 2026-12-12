//! "Show" tab: transport bar and layout. The timeline is in `timeline.rs`, the right panel in `inspector.rs`.

use crate::app::*;
use crate::i18n::ts;
use crate::autoshow;
use crate::model::{ColorMood, MidiSync};
use crate::ui::stage;
use egui::{vec2, Color32, RichText, Sense};

impl App {
    pub fn ui_show(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("transport").show(ctx, |ui| self.transport_bar(ui));
        self.cue_faders_panel(ctx);
        egui::SidePanel::right("inspector").default_width(340.0).min_width(280.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.inspector(ui));
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.project.songs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(ts("Nessun brano. Vai su «Brani e analisi» e carica le tracce MP3 di una canzone.")).size(16.0));
                });
                return;
            }
            let avail = ui.available_size();
            let stage_h = (avail.y * self.project.view.stage_frac).clamp(80.0, (avail.y - 160.0).max(80.0));
            let t = self.now();
            if self.project.settings.rack_mode() {
                ui.allocate_ui(vec2(avail.x, stage_h), |ui| {
                    ui.set_min_size(vec2(avail.x, stage_h));
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(ts("Modalità rack: anteprima 3D non disegnata su questo computer (si toglie nella scheda Live). Le luci in uscita non cambiano.")).color(Color32::GRAY));
                    });
                });
            } else if let Some(stage::StageClick::Fixture(id)) = stage::draw_perspective(ui, vec2(avail.x, stage_h), &self.project, &self.catalog, &self.states, self.sel_fixture, t, None, &[], &mut self.gobos) {
                let add = ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift);
                self.select_fixture(id, add);
            }
            // draggable divider between stage and timeline
            let (sp, spp) = ui.allocate_painter(vec2(avail.x, 8.0), Sense::drag());
            let hov = sp.hovered() || sp.dragged();
            spp.rect_filled(
                egui::Rect::from_center_size(sp.rect.center(), vec2(60.0, 3.0)),
                2.0,
                if hov { Color32::from_rgb(255, 200, 90) } else { Color32::from_rgb(80, 80, 95) },
            );
            if hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            if sp.dragged() {
                self.project.view.stage_frac = ((stage_h + sp.drag_delta().y) / avail.y.max(1.0)).clamp(0.1, 0.85);
            }
            self.timeline_controls(ui);
            let view_h = ui.available_height();
            egui::ScrollArea::vertical().id_salt("tl_scroll").auto_shrink([false, false]).show(ui, |ui| self.timeline(ui, view_h));
        });
        // keyboard
        let no_focus = ctx.memory(|m| m.focused().is_none());
        if no_focus {
            let (space, del, undo) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.modifiers.command && i.key_pressed(egui::Key::Z),
                )
            });
            if space {
                if self.is_playing() {
                    self.pause()
                } else {
                    self.play()
                }
            }
            if del {
                match self.sel {
                    Sel::Cue(i) => self.delete_cue(i),
                    Sel::Hit(i) if self.tl.hit_mode => self.delete_hit(i),
                    _ => {}
                }
            }
            if undo {
                self.do_undo();
            }
        }
    }

    pub fn delete_cue(&mut self, i: usize) {
        self.push_undo();
        if let Some(s) = self.cur_song_mut() {
            if i < s.cues.len() {
                s.cues.remove(i);
            }
            s.tidy_links();
        }
        self.sel = Sel::None;
    }
    pub fn delete_hit(&mut self, i: usize) {
        self.push_undo();
        if let Some(s) = self.cur_song_mut() {
            if i < s.hits.len() {
                s.hits.remove(i);
            }
        }
        self.sel = Sel::None;
    }

    fn transport_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            let names: Vec<String> = self.project.songs.iter().map(|s| format!("{:>3}  {}", s.program, s.name)).collect();
            let mut pick = self.song;
            egui::ComboBox::from_id_salt("song_pick")
                .width(230.0)
                .selected_text(names.get(self.song).cloned().unwrap_or_else(|| "—".into()))
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut pick, i, n);
                    }
                });
            if pick != self.song {
                self.select_song(pick);
            }
            ui.separator();
            let big = |s: &str| RichText::new(s).size(18.0);
            if ui.button(big("⏮")).on_hover_text(ts("Torna all'inizio")).clicked() {
                self.seek(0.0);
                self.tl.start = 0.0;
            }
            let playing = self.is_playing();
            if ui.button(big(if playing { "⏸" } else { "▶" })).on_hover_text(ts("Play / pausa (barra spaziatrice)")).clicked() {
                if playing {
                    self.pause()
                } else {
                    self.play()
                }
            }
            if ui.button(big("⏹")).on_hover_text(ts("Stop")).clicked() {
                self.stop();
            }
            // loop of the selected parts / scenes
            let span = self.selected_span();
            let on = self.loop_range.is_some();
            let tip = ts("Ripete in loop la parte o la scena selezionata. Per una sequenza: seleziona la prima e Maiusc+clic sull'ultima.");
            let b = ui.add_enabled(on || span.is_some(), egui::Button::selectable(on, big("🔁"))).on_hover_text(tip).on_disabled_hover_text(tip);
            if b.clicked() {
                if on {
                    self.loop_range = None;
                } else if let Some((a, z, _)) = &span {
                    self.loop_range = Some((*a, *z));
                    self.play_range(*a, None);
                }
            }
            if let Some((a, z)) = self.loop_range {
                ui.label(RichText::new(format!("{}–{}", fmt_time(a), fmt_time(z))).monospace().color(Color32::from_rgb(90, 200, 255)));
            } else if let Some((_, _, what)) = &span {
                ui.label(RichText::new(what).color(Color32::GRAY).size(11.0));
            }
            let t = self.now();
            let (bb, bpm, sec) = match self.cur_song() {
                Some(s) => (
                    s.analysis.as_ref().filter(|a| !a.free_time).map(|a| a.bar_beat(t)).unwrap_or_default(),
                    s.analysis.as_ref().map(|a| a.bpm).unwrap_or(0.0),
                    s.section_at(t).map(|i| s.sections[i].label.clone()).unwrap_or_default(),
                ),
                None => (String::new(), 0.0, String::new()),
            };
            ui.label(RichText::new(fmt_time(t)).monospace().size(20.0).color(Color32::from_rgb(255, 210, 90)));
            if !bb.is_empty() {
                ui.label(RichText::new(crate::i18n::t(&format!("battuta {bb}"))).monospace());
            }
            let free = self.cur_song().and_then(|s| s.analysis.as_ref()).map(|a| a.free_time).unwrap_or(false);
            if free {
                ui.label(RichText::new(crate::i18n::t(&format!("⌛ tempo libero · ~{bpm:.0} BPM"))).monospace().color(Color32::GRAY));
            } else {
                ui.label(RichText::new(crate::i18n::t(&format!("{bpm:.1} BPM"))).monospace().color(Color32::GRAY));
            }
            if !sec.is_empty() {
                ui.label(RichText::new(sec).strong());
            }
            ui.separator();
            if self.audio_for == Some(self.song) {
                let mut v = self.player.volume();
                ui.label("🔊");
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                    self.player.set_volume(v);
                }
            } else if self.project.settings.rack_mode() {
                ui.label(RichText::new(ts("Modalità rack: audio disattivato su questo computer")).color(Color32::GRAY));
            } else if self.cur_song().map(|s| !s.tracks.is_empty()).unwrap_or(false) {
                if self.job_running("Carico") || self.job_running("Analisi") {
                    ui.spinner();
                } else if !self.cur_song().map(crate::relink::song_has_audio).unwrap_or(false) {
                    if ui
                        .button(ts("🔗 Ricollega tracce audio…"))
                        .on_hover_text(ts("Indica la nuova cartella degli MP3 dopo aver spostato il progetto su un altro computer"))
                        .clicked()
                    {
                        self.relink_dialog();
                    }
                } else if ui.button(ts("🔈 Carica audio per l'anteprima")).clicked() {
                    self.start_load(self.song, false);
                }
            } else {
                ui.label(RichText::new(ts("anteprima senza audio")).color(Color32::GRAY));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(ts("💾 Esporta MIDI"), |ui| {
                    ui.label(
                        RichText::new(ts("Traccia di controllo delle luci da caricare nel player delle basi, unita ai file MIDI dei musicisti aggiunti al brano"))
                            .size(11.0)
                            .color(Color32::GRAY),
                    );
                    if ui.button(ts("Brano corrente…")).clicked() {
                        self.export_midi(false);
                        ui.close();
                    }
                    if ui.button(ts("Tutti i brani…")).clicked() {
                        self.export_midi(true);
                        ui.close();
                    }
                    ui.separator();
                    if self.project.settings.midi_sync == MidiSync::Scenes {
                        ui.checkbox(&mut self.project.settings.stop_note_at_end, ts("Nota di stop a fine brano"));
                    }
                    ui.separator();
                    ui.label(RichText::new(ts("Sincronia con il player")).color(Color32::GRAY));
                    let sync = &mut self.project.settings.midi_sync;
                    let before = *sync;
                    ui.selectable_value(sync, MidiSync::Time, ts("⏱ A tempo (consigliata)")).on_hover_text(ts(
                        "Il file contiene un marcatore di tempo ogni 2 secondi: puoi cambiare lo show, anche aggiungere, togliere e spostare scene, senza riesportare. Nessuna nota di stop: finito l'audio, lo show va avanti da solo fino all'ultima scena (anche se il player si ferma), finché non parte il brano successivo. Va riesportato solo se cambiano l'audio del brano, il numero di Program Change, il canale MIDI o i file MIDI dei musicisti.",
                    ));
                    ui.selectable_value(sync, MidiSync::Scenes, ts("🎬 Una nota per scena")).on_hover_text(ts(
                        "Come le versioni precedenti: una nota all'inizio di ogni scena. Aggiungendo, togliendo o spostando scene il file va riesportato.",
                    ));
                    if *sync != before {
                        self.status = ts("Sincronia cambiata: riesporta tutti i brani e ricaricali nel player").into();
                    }
                });
                ui.menu_button(ts("✨ Genera show"), |ui| {
                    if let Some(song) = self.cur_song_mut() {
                        // colours of the generated show (same choice as in the Songs tab)
                        let auto = autoshow::auto_mood(song.analysis.as_ref());
                        ui.label(RichText::new(ts("Colori")).color(Color32::GRAY));
                        for m in ColorMood::ALL {
                            let name = if m == ColorMood::Auto { crate::i18n::t(&format!("Secondo il mood del brano ({})", auto.label().to_lowercase())) } else { m.label().to_string() };
                            ui.selectable_value(&mut song.mood, m, name);
                        }
                        ui.separator();
                    }
                    if ui.button(ts("Con le regole automatiche")).clicked() {
                        self.regenerate_rules();
                        ui.close();
                    }
                    let busy = self.job_running("Claude");
                    if ui.add_enabled(!busy, egui::Button::new(ts("Con Claude Code (installato sul PC)"))).clicked() {
                        self.start_claude(self.song);
                        ui.close();
                    }
                });
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(ts("↶ Annulla"))).clicked() {
                    self.do_undo();
                }
            });
        });
        ui.add_space(3.0);
    }

    pub fn regenerate_rules(&mut self) {
        if self.cur_song().and_then(|s| s.analysis.as_ref()).is_none() {
            self.status = ts("Analizza prima il brano").into();
            return;
        }
        self.push_undo();
        let layout = autoshow::Layout::of(&self.project, &self.catalog);
        if let Some(s) = self.cur_song_mut() {
            let (c, h) = autoshow::generate(s, &layout);
            s.cues = c;
            s.hits = h;
        }
        self.sel = Sel::None;
        self.status = ts("Show rigenerato con le regole automatiche (Annulla per tornare indietro)").into();
    }

    // ------------------------------------------------------------ inspector

}