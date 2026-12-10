//! The window of the fixture lab (see `crate::lab`): the channels of the patched fixture,
//! the value being tried with the slow sweep and the "changed!" key, the ranges of the
//! channel (colours, gobos, shutter, …) and the export of the new OFL file.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::lab::{Func, Lab, SegKind, Slot, SlotKind, Sweep};
use crate::live::LabOut;
use crate::model::SlotInfo;
use egui::{vec2, Color32, Key, Modifiers, RichText};
use std::time::Instant;

/// Quick colours of the wheels: (name, RGB).
const PALETTE: [(&str, [u8; 3]); 16] = [
    ("White", [255, 255, 255]),
    ("Red", [255, 0, 0]),
    ("Orange", [255, 128, 0]),
    ("Yellow", [255, 255, 0]),
    ("Light green", [128, 255, 128]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Light blue", [128, 192, 255]),
    ("Blue", [0, 0, 255]),
    ("Dark blue", [0, 0, 160]),
    ("Purple", [128, 0, 255]),
    ("Magenta", [255, 0, 255]),
    ("Pink", [255, 128, 192]),
    ("UV", [100, 0, 255]),
    ("CTO", [255, 200, 140]),
    ("CTB", [200, 220, 255]),
];

const WARN: Color32 = Color32::from_rgb(255, 170, 90);
const OK: Color32 = Color32::from_rgb(80, 220, 120);

impl App {
    /// Open the lab on a patched fixture: its model must come from a library file.
    pub fn open_lab(&mut self, fixture_id: u32) {
        let Some(f) = self.project.fixtures.iter().find(|f| f.id == fixture_id) else { return };
        let Some(def) = self.project.def(&self.catalog, &f.def_id) else { return };
        let path = match crate::ofl::path_of_id(&def.id) {
            Some(p) if p.is_file() => p,
            _ => {
                self.status = ts("Il laboratorio parte solo da un modello della libreria OFL o della libreria locale").into();
                return;
            }
        };
        let mode = def.id.split_once('|').map(|x| x.1).unwrap_or("").to_string();
        let fx = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
        match fx.and_then(|fx| Lab::new(fx, &mode, f.id, f.address)) {
            Ok(mut lab) => {
                lab.gobos = crate::ofl::gobo_list();
                lab.select(0);
                self.lab = Some(lab);
                self.lab_close_ask = false;
            }
            Err(e) => self.status = t(&format!("Impossibile aprire il laboratorio: {}", e)),
        }
    }

    /// Keys of the lab (before the tabs, which use Space too): Space = go up / changed!,
    /// Enter = a new range here, arrows = ±1.
    pub fn lab_keys(&mut self, ctx: &egui::Context) {
        let Some(lab) = self.lab.as_mut() else { return };
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, enter, left, right) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Space),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                i.consume_key(Modifiers::NONE, Key::ArrowRight),
            )
        });
        if space {
            lab.space(Instant::now());
        }
        if left {
            lab.nudge(-1);
        }
        if right {
            lab.nudge(1);
        }
        if enter {
            lab.mark_here();
        }
    }

    pub fn ui_lab(&mut self, ctx: &egui::Context) {
        // what goes out on DMX
        let want = self.lab.as_mut().map(|lab| {
            if let Some(f) = self.project.fixtures.iter().find(|f| f.id == lab.fixture_id) {
                lab.address = f.address;
            }
            LabOut { address: lab.address, values: lab.values(), solo: lab.solo }
        });
        let (dmx_on, dmx_ok) = match self.shared.lock() {
            Ok(mut s) => {
                if s.lab != want {
                    s.lab = want;
                }
                (s.dmx.port.is_some(), s.dmx_status.starts_with("Collegato"))
            }
            Err(_) => (false, false),
        };
        let Some(lab) = self.lab.as_mut() else { return };
        if lab.tick(Instant::now()) {
            ctx.request_repaint();
        }
        let gobos = &mut self.gobos;
        let mut open = true;
        let mut close = false;
        let mut export = false;
        // never taller than the window of the program: the export button stays in view
        let screen = ctx.screen_rect();
        let max = vec2(screen.width() - 40.0, screen.height() - 90.0);
        let size = vec2(1000.0, 680.0).min(max);
        // (a new id: the size remembered by an older version, taller than the screen, is forgotten)
        egui::Window::new(ts("🧪 Laboratorio fixture"))
            .id(egui::Id::new("fixture_lab_v2"))
            .open(&mut open)
            .default_size(size)
            .default_pos(screen.center() - size / 2.0)
            .max_size(max)
            .min_size(vec2(760.0, 520.0).min(max))
            .constrain(true)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("lab_top").show_inside(ui, |ui| {
                    ui.label(RichText::new(t(&format!("Parti da: {} · modo {} · indirizzo {} · {} canali", lab.source_name, lab.mode_name, lab.address, lab.chans.len()))).strong());
                    ui.horizontal(|ui| {
                        ui.label(ts("Nome del nuovo faro"));
                        if ui.add(egui::TextEdit::singleline(&mut lab.name).desired_width(280.0)).changed() {
                            lab.dirty = true;
                        }
                        ui.checkbox(&mut lab.solo, ts("Spegni gli altri fari"));
                    });
                    if !dmx_on {
                        ui.label(RichText::new(ts("L'uscita DMX non è collegata: collegala nella scheda Live per vedere il faro.")).color(WARN));
                    } else if !dmx_ok {
                        ui.label(RichText::new(ts("L'uscita DMX non risponde: controlla l'interfaccia nella scheda Live.")).color(WARN));
                    }
                    ui.collapsing(ts("Come funziona"), |ui| {
                        for line in [
                            "1. Scegli un canale a sinistra e dì cosa fa (Funzione). Gli altri canali restano al loro valore di base: dimmer al massimo, shutter aperto, il resto a 0 (lo cambi a sinistra).",
                            "2. Per trovare dove cambiano colori e gobo: Spazio fa salire il valore piano piano; quando vedi cambiare premi di nuovo Spazio (CAMBIATO!).",
                            "3. Il valore torna un po' indietro: con le frecce ← → trova il primo valore col colore o gobo nuovo e premi Invio: lì comincia un nuovo tratto. Scegli il colore o il gobo del tratto, poi Spazio per continuare.",
                            "4. Colori e gobo trovati valgono per tutti i modi DMX del faro (es. 11 e 13 canali). Alla fine esporta il file JSON OFL: non viene salvato nel programma, lo importi tu se vuoi.",
                        ] {
                            ui.label(RichText::new(ts(line)).size(11.5));
                        }
                    });
                    ui.add_space(4.0);
                });
                // always at the bottom
                egui::TopBottomPanel::bottom("lab_bottom").show_inside(ui, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(ts("💾 Esporta JSON OFL…")).strong()).clicked() {
                            export = true;
                        }
                        if ui.button(ts("Chiudi")).clicked() {
                            close = true;
                        }
                        if !lab.msg.is_empty() {
                            ui.label(RichText::new(&lab.msg).size(11.5));
                        }
                    });
                });
                // ---------------------------------------------- channels
                egui::SidePanel::left("lab_chans_panel").resizable(false).exact_width(310.0).show_inside(ui, |ui| {
                    ui.label(RichText::new(ts("Canali")).strong());
                    egui::ScrollArea::vertical().id_salt("lab_chans").max_height((ui.available_height() - 34.0).max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
                        egui::Grid::new("lab_chan_grid").num_columns(2).striped(true).show(ui, |ui| {
                            let mut pick = None;
                            for (i, c) in lab.chans.iter_mut().enumerate() {
                                let mark = if c.touched { " ✎" } else { "" };
                                let text = format!("{}. {}{}\n{}", i + 1, c.name, mark, ts(c.func.label()));
                                let r = ui.selectable_label(i == lab.sel, RichText::new(text).size(12.0)).on_hover_text(t(&format!("Nel faro di partenza: {}", c.label)));
                                if r.clicked() {
                                    pick = Some(i);
                                }
                                ui.add(egui::DragValue::new(&mut c.base).range(0..=255)).on_hover_text(ts("Valore di base: quello che il canale tiene mentre ne provi un altro"));
                                ui.end_row();
                            }
                            if let Some(i) = pick {
                                lab.select(i);
                            }
                        });
                    });
                    if ui.button(ts("Valori di base sicuri")).on_hover_text(ts("Dimmer al massimo, shutter aperto, pan e tilt al centro, il resto spento")).clicked() {
                        for c in &mut lab.chans {
                            c.base = c.safe_value();
                        }
                    }
                });
                // ---------------------------------------------- the selected channel
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    lab_channel(ui, lab, gobos);
                });
            });
        if export {
            let today = crate::lab::today();
            match lab.export(&today) {
                Ok(fx) => {
                    let file = format!("{}.json", crate::lab::file_key(&lab.name));
                    if let Some(p) = rfd::FileDialog::new().add_filter(ts("Fixture Open Fixture Library"), &["json"]).set_file_name(file).save_file() {
                        let text = serde_json::to_string_pretty(&fx).unwrap_or_default();
                        match std::fs::write(&p, text + "\n") {
                            Ok(()) => {
                                lab.msg = t(&format!("Esportato in {}", p.display()));
                                lab.dirty = false;
                            }
                            Err(e) => lab.msg = t(&format!("Impossibile salvare: {}", e)),
                        }
                    }
                }
                Err(e) => lab.msg = t(&e),
            }
        }
        if !open || close {
            if lab.dirty && !self.lab_close_ask {
                self.lab_close_ask = true;
            } else if !lab.dirty {
                self.close_lab();
                return;
            }
        }
        if self.lab_close_ask {
            let (mut yes, mut no) = (false, false);
            egui::Window::new(ts("Chiudere il laboratorio?"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.label(ts("Ci sono modifiche non esportate: chiudendo vanno perse."));
                    ui.horizontal(|ui| {
                        yes = ui.button(ts("Chiudi senza esportare")).clicked();
                        no = ui.button(ts("Annulla")).clicked();
                    });
                });
            if yes {
                self.close_lab();
            } else if no {
                self.lab_close_ask = false;
            }
        }
    }

    pub fn close_lab(&mut self) {
        self.lab = None;
        self.lab_close_ask = false;
        if let Ok(mut s) = self.shared.lock() {
            s.lab = None;
        }
    }
}

/// The right part: function, value, sweep and ranges of the selected channel.
fn lab_channel(ui: &mut egui::Ui, lab: &mut Lab, gobos: &mut crate::gobo::Gobos) {
    let sel = lab.sel;
    let Some(c) = lab.chans.get(sel) else { return };
    let editable = c.key.is_some();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t(&format!("Canale {}", sel + 1))).strong().size(16.0));
        if !editable {
            ui.label(RichText::new(ts("(canale fine o di matrice: si prova ma non si modifica)")).color(Color32::GRAY));
        }
    });
    if editable {
        let c = &mut lab.chans[sel];
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(ts("Nome"));
            changed |= ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(200.0)).changed();
            ui.label(ts("Funzione"));
            let mut f = c.func;
            egui::ComboBox::from_id_salt("lab_func").width(200.0).selected_text(ts(f.label())).show_ui(ui, |ui| {
                for x in Func::ALL {
                    ui.selectable_value(&mut f, x, ts(x.label()));
                }
            });
            if f != c.func {
                c.set_func(f);
                lab.seg = 0;
                changed = true;
            }
        });
        if changed {
            lab.chans[sel].touched = true;
            lab.dirty = true;
        }
    }
    // the value being tried
    ui.horizontal(|ui| {
        ui.label(ts("Valore"));
        ui.spacing_mut().slider_width = 360.0;
        let r = ui.add(egui::Slider::new(&mut lab.value, 0..=255).trailing_fill(true));
        if r.dragged() && matches!(lab.sweep, Sweep::Up(_)) {
            lab.sweep = Sweep::Still;
        }
        if ui.button("◀").on_hover_text(ts("−1 (freccia sinistra)")).clicked() {
            lab.nudge(-1);
        }
        if ui.button("▶").on_hover_text(ts("+1 (freccia destra)")).clicked() {
            lab.nudge(1);
        }
        if ui.button(ts("Usa come base")).on_hover_text(ts("Il canale terrà questo valore mentre provi gli altri")).clicked() {
            lab.chans[sel].base = lab.value;
        }
    });
    ui.horizontal(|ui| {
        match lab.sweep {
            Sweep::Up(_) => {
                let b = egui::Button::new(RichText::new(ts("CAMBIATO! (Spazio)")).strong().size(18.0).color(Color32::BLACK)).fill(Color32::from_rgb(255, 190, 70)).min_size(vec2(220.0, 40.0));
                if ui.add(b).clicked() {
                    lab.changed();
                }
                if ui.button(ts("⏸ Pausa")).clicked() {
                    lab.sweep = Sweep::Still;
                }
            }
            _ => {
                let label = if lab.value == 255 { ts("▶ Sali da 0 (Spazio)").to_string() } else { t(&format!("▶ Sali da {} (Spazio)", lab.value)) };
                if ui.add(egui::Button::new(RichText::new(label).strong()).min_size(vec2(220.0, 40.0))).clicked() {
                    lab.space(Instant::now());
                }
                if ui.button(ts("⏮ Da 0")).clicked() {
                    lab.value = 0;
                    lab.sweep = Sweep::Up(Instant::now());
                }
                if editable && ui.button(ts("⤓ Nuovo tratto da qui (Invio)")).clicked() {
                    lab.mark_here();
                }
            }
        }
        ui.label(ts("Velocità"));
        ui.add(egui::Slider::new(&mut lab.step_ms, 60..=1000).logarithmic(true).suffix(ts(" ms per valore")));
    });
    if let Sweep::Refine(at) = lab.sweep {
        ui.label(
            RichText::new(t(&format!(
                "Cambiato verso {}: con ← → trova il primo valore col nuovo colore o gobo, poi Invio (nuovo tratto da lì). Spazio per continuare a salire.",
                at
            )))
            .color(Color32::from_rgb(255, 210, 90)),
        );
    }
    if !editable {
        return;
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new(ts("Tratti del canale")).strong());
        if ui.button(ts("Ricomincia da zero")).on_hover_text(ts("Un solo tratto su tutti i valori: poi li segni salendo con Spazio")).clicked() {
            lab.chans[sel].restart();
            lab.seg = 0;
            lab.dirty = true;
        }
    });
    let now_seg = lab.chans[sel].seg_at(lab.value);
    let func = lab.chans[sel].func;
    let mut goto: Option<(usize, u8)> = None;
    let mut remove: Option<usize> = None;
    let mut changed = false;
    egui::ScrollArea::vertical().id_salt("lab_segs").max_height((ui.available_height() - 24.0).max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
        let c = &mut lab.chans[sel];
        let n = c.segs.len();
        for i in 0..n {
            let end = c.seg_end(i);
            let lo = if i == 0 { 0 } else { c.segs[i - 1].start + 1 };
            let hi = if i + 1 < n { c.segs[i + 1].start - 1 } else { 255 };
            ui.horizontal(|ui| {
                let here = i == now_seg;
                let text = RichText::new(format!("{:>3}–{:<3}", c.segs[i].start, end)).monospace().color(if here { Color32::from_rgb(255, 210, 90) } else { ui.visuals().text_color() });
                if ui.selectable_label(lab.seg == i, text).on_hover_text(ts("Prova questo tratto (valore a metà)")).clicked() {
                    goto = Some((i, c.segs[i].start / 2 + end / 2));
                }
                if i > 0 {
                    let mut st = c.segs[i].start;
                    if ui.add(egui::DragValue::new(&mut st).range(lo..=hi)).on_hover_text(ts("Primo valore del tratto")).changed() {
                        c.segs[i].start = st;
                        changed = true;
                    }
                } else {
                    ui.add_enabled(false, egui::DragValue::new(&mut 0u8));
                }
                let g = &mut c.segs[i];
                let mut kinds: Vec<SegKind> = func.kinds().to_vec();
                if !kinds.contains(&g.kind) {
                    kinds.push(g.kind);
                }
                egui::ComboBox::from_id_salt(("lab_kind", i)).width(140.0).selected_text(ts(g.kind.label())).show_ui(ui, |ui| {
                    for k in kinds {
                        changed |= ui.selectable_value(&mut g.kind, k, ts(k.label())).changed();
                    }
                });
                match g.kind {
                    SegKind::Slot | SegKind::Shake => changed |= slot_ui(ui, &mut g.slot, func, g.kind, i, &lab.gobos, gobos),
                    SegKind::Rotation => {
                        changed |= ui.selectable_value(&mut g.cw, true, ts("↻ orario")).changed();
                        changed |= ui.selectable_value(&mut g.cw, false, ts("↺ antiorario")).changed();
                    }
                    SegKind::Other if g.orig.is_some() => {
                        let text = match g.name.split_once(" | ") {
                            Some((a, b)) => t(&format!("tra «{}» e «{}»", a, b)),
                            None => g.name.clone(),
                        };
                        ui.label(RichText::new(text).size(11.0).color(Color32::GRAY)).on_hover_text(ts("Come nel faro di partenza"));
                    }
                    SegKind::Other | SegKind::Reset => {
                        changed |= ui.add(egui::TextEdit::singleline(&mut g.name).hint_text(ts("descrizione")).desired_width(180.0)).changed();
                    }
                    _ => {}
                }
                if i > 0 && ui.small_button("🗑").on_hover_text(ts("Unisci al tratto prima")).clicked() {
                    remove = Some(i);
                }
            });
        }
    });
    if changed {
        lab.chans[sel].touched = true;
        lab.dirty = true;
    }
    if let Some(i) = remove {
        lab.chans[sel].remove_seg(i);
        lab.seg = i - 1;
        lab.dirty = true;
    }
    if let Some((i, v)) = goto {
        lab.seg = i;
        lab.value = v;
        lab.sweep = Sweep::Still;
    }
    if lab.chans[sel].func.is_wheel() {
        ui.label(RichText::new(ts("Colori e gobo valgono per tutti i modi DMX che usano questa ruota.")).size(11.0).color(OK));
    }
}

/// Colour or gobo of a wheel range. Returns true when something changed.
fn slot_ui(ui: &mut egui::Ui, slot: &mut Slot, func: Func, kind: SegKind, i: usize, list: &[(String, String)], gobos: &mut crate::gobo::Gobos) -> bool {
    let mut changed = false;
    let kinds: &[SlotKind] = match func {
        Func::ColorWheel => &[SlotKind::Open, SlotKind::Color],
        Func::GoboWheel => &[SlotKind::Open, SlotKind::Gobo],
        _ => &[SlotKind::Open, SlotKind::Color, SlotKind::Gobo],
    };
    let label = |k: SlotKind| match k {
        SlotKind::Open => ts("Aperto"),
        SlotKind::Color => ts("Colore"),
        SlotKind::Gobo => ts("Gobo"),
    };
    if kind == SegKind::Slot {
        egui::ComboBox::from_id_salt(("lab_slot", i)).width(80.0).selected_text(label(slot.kind)).show_ui(ui, |ui| {
            for k in kinds {
                changed |= ui.selectable_value(&mut slot.kind, *k, label(*k)).changed();
            }
        });
    } else if slot.kind != SlotKind::Gobo {
        // the gobo that shakes
        slot.kind = SlotKind::Gobo;
        changed = true;
    }
    match slot.kind {
        SlotKind::Open => {}
        SlotKind::Color => {
            changed |= ui.color_edit_button_srgb(&mut slot.color).changed();
            ui.menu_button("🎨", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(240.0);
                    for (name, rgb) in PALETTE {
                        let b = egui::Button::new("").fill(crate::ui::c32(rgb)).min_size(vec2(26.0, 26.0));
                        if ui.add(b).on_hover_text(name).clicked() {
                            slot.color = rgb;
                            slot.name = name.to_string();
                            changed = true;
                            ui.close();
                        }
                    }
                });
            });
            changed |= ui.add(egui::TextEdit::singleline(&mut slot.name).hint_text(ts("nome (in inglese per OFL)")).desired_width(130.0)).changed();
        }
        SlotKind::Gobo => {
            let thumb = |gobos: &mut crate::gobo::Gobos, ui: &mut egui::Ui, res: &str, size: f32| {
                let info = SlotInfo { typ: "Gobo".into(), resource: res.to_string(), ..Default::default() };
                let tex = gobos.image(ui.ctx(), &info, (0, 0)).tex.id();
                ui.add(egui::Image::new((tex, vec2(size, size))).bg_fill(Color32::BLACK));
            };
            if !slot.gobo.is_empty() {
                thumb(gobos, ui, &slot.gobo, 26.0);
            }
            let shown = list.iter().find(|g| g.0 == slot.gobo).map(|g| g.1.clone()).unwrap_or_else(|| ts("immagine…").to_string());
            egui::ComboBox::from_id_salt(("lab_gobo", i)).width(150.0).height(420.0).selected_text(shown).show_ui(ui, |ui| {
                if ui.selectable_label(slot.gobo.is_empty(), ts("— nessuna immagine —")).clicked() {
                    slot.gobo.clear();
                    changed = true;
                }
                for (res, name) in list {
                    ui.horizontal(|ui| {
                        thumb(gobos, ui, res, 32.0);
                        if ui.selectable_label(slot.gobo == *res, name).clicked() {
                            slot.gobo = res.clone();
                            changed = true;
                        }
                    });
                }
            });
            changed |= ui.add(egui::TextEdit::singleline(&mut slot.name).hint_text(ts("nome")).desired_width(110.0)).changed();
        }
    }
    changed
}
