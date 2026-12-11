//! DMX output thread: renders the show at a fixed rate and sends it to a
//! USB-DMX interface (FTDI "Open DMX" style: serial break + 250 kbaud).
//! Rendering happens here, not in the window, so the show keeps running
//! even when the window is minimized.

use crate::engine;
use crate::live::SharedHandle;
use std::io::Write;
use std::time::{Duration, Instant};

pub struct PortInfo {
    pub name: String,
    pub desc: String,
}

pub fn ports() -> Vec<PortInfo> {
    match serialport::available_ports() {
        Ok(v) => v
            .into_iter()
            .map(|p| {
                let desc = match &p.port_type {
                    serialport::SerialPortType::UsbPort(u) => format!(
                        "USB {}{}",
                        u.product.clone().unwrap_or_default(),
                        u.manufacturer.as_ref().map(|m| format!(" ({m})")).unwrap_or_default()
                    ),
                    serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                    serialport::SerialPortType::PciPort => "PCI".into(),
                    serialport::SerialPortType::Unknown => String::new(),
                };
                PortInfo { name: p.port_name, desc }
            })
            .collect(),
        Err(_) => vec![],
    }
}

fn open(name: &str) -> Result<Box<dyn serialport::SerialPort>, String> {
    serialport::new(name, 250_000)
        .data_bits(serialport::DataBits::Eight)
        .stop_bits(serialport::StopBits::Two)
        .parity(serialport::Parity::None)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(200))
        .open()
        .map_err(|e| format!("Impossibile aprire {name}: {e}"))
}

fn send(port: &mut Box<dyn serialport::SerialPort>, uni: &[u8; 512]) -> Result<(), String> {
    port.set_break().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_micros(150));
    port.clear_break().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_micros(20));
    let mut frame = Vec::with_capacity(513);
    frame.push(0u8);
    frame.extend_from_slice(uni);
    port.write_all(&frame).map_err(|e| e.to_string())?;
    port.flush().map_err(|e| e.to_string())
}

pub fn spawn(shared: SharedHandle) {
    std::thread::Builder::new()
        .name("dmx-output".into())
        .spawn(move || {
            let catalog = crate::catalog::builtin();
            let mut port: Option<(String, Box<dyn serialport::SerialPort>)> = None;
            let mut retry_at = Instant::now();
            loop {
                let frame_start = Instant::now();
                let (project, t, song_idx, (blackout, master, front), identify, want, fps, test, manual, aims, lab, standard) = {
                    let mut s = crate::live::lock(&shared);
                    let (bo, fr) = s.out_levels();
                    let ident = match &s.identify {
                        Some((ids, at)) if at.elapsed() < Duration::from_secs(3) => Some(ids.clone()),
                        Some(_) => {
                            s.identify = None;
                            None
                        }
                        None => None,
                    };
                    (
                        s.project.clone(),
                        s.transport.pos(),
                        s.transport.song,
                        engine::out_mix(s.master, bo, fr),
                        ident,
                        s.dmx.port.clone(),
                        s.dmx.fps.clamp(10, 44),
                        s.test_channels.clone(),
                        s.manual.clone(),
                        s.aim_preview.clone(),
                        s.lab.clone(),
                        s.standard_now(),
                    )
                };
                let song = project.songs.get(song_idx);
                // blackout and "identify" win over the hand-set channels
                let plain = !blackout && identify.is_none();
                let lit_front = identify.is_none();
                let mut frame = engine::render_frame(&engine::RenderInput {
                    project: &project,
                    catalog: &catalog,
                    song,
                    t,
                    blackout,
                    identify,
                    master,
                });
                if let (true, Some((kind, level, since))) = (lit_front, standard) {
                    let song = crate::autoshow::standard_song(&project, &catalog, kind == crate::live::Standard::Fast);
                    engine::apply_standard(&project, &catalog, &mut frame, &song, since, level, master);
                }
                if lit_front {
                    engine::apply_front(&project, &catalog, &mut frame, front);
                }
                if let (true, Some((aims, light))) = (plain, &aims) {
                    engine::apply_aims_frame(&project, &catalog, &mut frame, aims, *light);
                }
                let mut uni = engine::frame_universe(&project, &catalog, &frame);
                if plain {
                    engine::apply_manual(&project, &catalog, &manual, &mut uni);
                }
                if let Some(test) = test {
                    uni = [0; 512];
                    for (c, v) in test {
                        if c < 512 {
                            uni[c] = v;
                        }
                    }
                }
                // the fixture lab wins over everything
                if let Some(lab) = lab {
                    if lab.solo {
                        uni = [0; 512];
                    }
                    for (i, v) in lab.values.iter().enumerate() {
                        let a = lab.address as usize + i;
                        if (1..=512).contains(&a) {
                            uni[a - 1] = *v;
                        }
                    }
                }

                // open / close the port when the configuration changes
                let mut status: Option<String> = None;
                match (&want, &port) {
                    (None, Some(_)) => {
                        port = None;
                        status = Some("Uscita DMX non collegata".into());
                    }
                    (Some(w), Some((n, _))) if w != n => {
                        port = None;
                    }
                    _ => {}
                }
                if port.is_none() {
                    if let Some(w) = &want {
                        if Instant::now() >= retry_at {
                            match open(w) {
                                Ok(p) => {
                                    status = Some(format!("Collegato a {w}"));
                                    port = Some((w.clone(), p));
                                }
                                Err(e) => {
                                    status = Some(e);
                                    retry_at = Instant::now() + Duration::from_secs(2);
                                }
                            }
                        }
                    }
                }
                let mut sent = false;
                if let Some((n, p)) = port.as_mut() {
                    match send(p, &uni) {
                        Ok(()) => sent = true,
                        Err(e) => {
                            status = Some(format!("Errore su {n}: {e}"));
                            port = None;
                            retry_at = Instant::now() + Duration::from_secs(2);
                        }
                    }
                }
                {
                    let mut s = crate::live::lock(&shared);
                    s.universe = uni;
                    if sent {
                        s.dmx_frames += 1;
                    }
                    if let Some(st) = status {
                        s.dmx_status = st;
                    }
                }
                let period = Duration::from_secs_f64(1.0 / fps as f64);
                let el = frame_start.elapsed();
                if el < period {
                    std::thread::sleep(period - el);
                }
            }
        })
        .ok();
}
