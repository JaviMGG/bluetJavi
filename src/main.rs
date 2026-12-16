use chrono::Local;
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
use std::collections::{HashMap, VecDeque};
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const HISTORY_LEN: usize = 40;

// Color fijo de la casilla seleccionada (idéntico en modo claro y oscuro)
const CARD_SELECTED_BG: Color32 = Color32::from_rgb(229, 228, 215);
const MINI_THUMB_BG: Color32 = Color32::from_rgb(20, 24, 30);
const MINI_ORANGE: Color32 = Color32::from_rgb(245, 150, 70);
const MINI_ALERT: Color32 = Color32::from_rgb(217, 107, 67);

// ───────────────────────── Tema ─────────────────────────

#[derive(Clone, Copy)]
struct Theme {
    bg_main: Color32,
    bg_panel: Color32,
    bg_card_idle: Color32,
    bg_card_hover: Color32,
    bg_chart_box: Color32,
    bg_top_bar: Color32,
    top_bar_text: Color32,
    top_bar_muted: Color32,
    selected_border: Color32,
    selected_border_inner: Color32,
    selected_text: Color32,
    selected_subtext: Color32,
    text_primary: Color32,
    text_muted: Color32,
    border_dim: Color32,
    accent: Color32,
    accent_deep: Color32,
    alert: Color32,
    chart_value: Color32,
}

impl Theme {
    fn dark() -> Self {
        Self {
            bg_main: Color32::from_rgb(22, 26, 32),
            bg_panel: Color32::from_rgb(30, 36, 44),
            bg_card_idle: Color32::from_rgb(36, 43, 53),
            bg_card_hover: Color32::from_rgb(44, 53, 65),
            bg_chart_box: Color32::from_rgb(18, 22, 28),
            bg_top_bar: Color32::from_rgb(208, 214, 222),
            top_bar_text: Color32::from_rgb(22, 26, 32),
            top_bar_muted: Color32::from_rgb(72, 80, 92),
            selected_border: Color32::WHITE,
            selected_border_inner: Color32::from_rgba_unmultiplied(255, 255, 255, 175),
            selected_text: Color32::from_rgb(22, 26, 32),
            selected_subtext: Color32::from_rgb(72, 80, 92),
            // Semitransparente para que no sea un blanco tan duro sobre fondo oscuro
            text_primary: Color32::from_rgba_unmultiplied(234, 238, 244, 200),
            text_muted: Color32::from_rgb(150, 160, 174),
            border_dim: Color32::from_rgb(54, 64, 76),
            accent: Color32::from_rgb(245, 150, 70),
            accent_deep: Color32::from_rgb(232, 120, 40),
            alert: Color32::from_rgb(210, 70, 70),
            chart_value: Color32::from_rgb(229, 234, 242),
        }
    }

    fn light() -> Self {
        Self {
            bg_main: Color32::from_rgb(238, 234, 228),
            bg_panel: Color32::from_rgb(230, 225, 218),
            bg_card_idle: Color32::from_rgb(222, 216, 208),
            bg_card_hover: Color32::from_rgb(230, 223, 214),
            bg_chart_box: Color32::from_rgb(244, 241, 236),
            bg_top_bar: Color32::from_rgb(226, 214, 198),
            top_bar_text: Color32::from_rgb(30, 24, 20),
            top_bar_muted: Color32::from_rgb(92, 80, 70),
            selected_border: Color32::from_rgb(15, 17, 20),
            selected_border_inner: Color32::from_rgba_unmultiplied(15, 17, 20, 155),
            selected_text: Color32::from_rgb(18, 21, 26),
            selected_subtext: Color32::from_rgb(64, 72, 84),
            text_primary: Color32::from_rgb(30, 24, 20),
            text_muted: Color32::from_rgb(110, 98, 88),
            border_dim: Color32::from_rgb(190, 180, 168),
            accent: Color32::from_rgb(214, 110, 40),
            accent_deep: Color32::from_rgb(168, 76, 18),
            alert: Color32::from_rgb(190, 50, 50),
            chart_value: Color32::from_rgb(30, 24, 20),
        }
    }
}

// ───────────────────────── Modelo ─────────────────────────

#[derive(Clone)]
struct BtDevice {
    mac: String,
    name: String,
    icon: String,
    paired: bool,
    connected: bool,
    rssi: Option<i16>,
}

impl BtDevice {
    // Intensidad 0..100 a partir del RSSI (-100 dBm = 0 %, -40 dBm = 100 %)
    fn signal_pct(&self) -> u8 {
        match self.rssi {
            Some(r) => ((r as i32 + 100) * 100 / 60).clamp(0, 100) as u8,
            None => 0,
        }
    }

    fn kind_label(&self) -> &'static str {
        match self.icon.as_str() {
            "audio-headset" | "audio-headphones" => "Auriculares",
            "audio-card" | "audio-speakers" => "Altavoz",
            "input-mouse" => "Ratón",
            "input-keyboard" => "Teclado",
            "input-gaming" => "Mando",
            "phone" => "Teléfono",
            "computer" => "Ordenador",
            "video-display" => "Pantalla",
            _ => "Dispositivo",
        }
    }

    fn status_label(&self) -> &'static str {
        if self.connected {
            "Conectado"
        } else if self.paired {
            "Emparejado"
        } else if self.rssi.is_some() {
            "Disponible"
        } else {
            "Fuera de alcance"
        }
    }
}

#[derive(Clone, Default)]
struct Adapter {
    available: bool,
    powered: bool,
    name: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Connect,
    Disconnect,
    Forget,
    Power(bool),
}

enum BgMessage {
    Refreshed {
        adapter: Adapter,
        devices: Vec<BtDevice>,
        demo: bool,
    },
    DevicePolled {
        mac: String,
        rssi: Option<i16>,
        connected: bool,
        paired: bool,
    },
    ActionDone {
        action: Action,
        ok: bool,
        message: String,
        mac: Option<String>,
    },
}

struct BluetJaviApp {
    devices: Vec<BtDevice>,
    selected_idx: usize,
    adapter: Adapter,
    dark_mode: bool,
    demo_mode: bool,

    // Historial de intensidad por dispositivo (se conserva al cambiar de pestaña)
    histories: HashMap<String, VecDeque<f32>>,
    signal_history: VecDeque<f32>,
    last_history_tick: Instant,
    last_read_str: String,

    // Estado en segundo plano
    is_scanning: bool,
    is_busy: bool,
    is_polling: bool,
    status_banner: Option<(bool, String)>,
    rx: mpsc::Receiver<BgMessage>,
    tx: mpsc::Sender<BgMessage>,
}

// ───────────────────────── Backend (bluetoothctl) ─────────────────────────

// Ejecuta bluetoothctl y devuelve stdout+stderr; None si no está instalado
fn run_bt(args: &[&str]) -> Option<String> {
    Command::new("bluetoothctl")
        .args(args)
        .output()
        .ok()
        .map(|o| {
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
        })
}

// Lee un campo "Clave: valor" de la salida de bluetoothctl
fn field(out: &str, key: &str) -> Option<String> {
    for line in out.lines() {
        if let Some(rest) = line.trim().strip_prefix(key) {
            if let Some(v) = rest.strip_prefix(':') {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn query_adapter() -> Adapter {
    match run_bt(&["show"]) {
        Some(out) if out.contains("Controller") => Adapter {
            available: true,
            powered: field(&out, "Powered").as_deref() == Some("yes"),
            name: field(&out, "Alias")
                .or_else(|| field(&out, "Name"))
                .unwrap_or_default(),
        },
        _ => Adapter::default(),
    }
}

fn read_rssi_dbus(mac: &str) -> Option<i16> {
    let path = format!("/org/bluez/hci0/dev_{}", mac.replace(':', "_"));
    let out = Command::new("busctl")
        .args([
            "get-property",
            "org.bluez",
            &path,
            "org.bluez.Device1",
            "RSSI",
        ])
        .output()
        .ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // formato esperado: "n -52"
    text.split_whitespace()
        .last()
        .and_then(|v| v.parse::<i16>().ok())
}

fn read_device(mac: &str, fallback_name: &str) -> BtDevice {
    let info = run_bt(&["info", mac]).unwrap_or_default();
    let rssi = field(&info, "RSSI")
        .and_then(|v| v.parse::<i16>().ok())
        .or_else(|| read_rssi_dbus(mac));
    BtDevice {
        mac: mac.to_string(),
        name: field(&info, "Alias").unwrap_or_else(|| fallback_name.to_string()),
        icon: field(&info, "Icon").unwrap_or_default(),
        paired: field(&info, "Paired").as_deref() == Some("yes"),
        connected: field(&info, "Connected").as_deref() == Some("yes"),
        rssi,
    }
}

fn list_devices() -> Vec<BtDevice> {
    let out = run_bt(&["devices"]).unwrap_or_default();
    let mut list: Vec<BtDevice> = out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Device "))
        .filter_map(|rest| rest.split_once(' '))
        .map(|(mac, name)| read_device(mac, name))
        .collect();
    list.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.paired.cmp(&a.paired))
            .then(b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)))
    });
    list
}

// Escaneo activo de unos segundos; bluetoothctl se detiene solo
fn discover() {
    let _ = run_bt(&["--timeout", "6", "scan", "on"]);
}

fn run_action(action: Action, mac: &str) -> (bool, String) {
    match action {
        Action::Power(on) => {
            let arg = if on { "on" } else { "off" };
            let ok = run_bt(&["power", arg]).is_some_and(|o| o.contains("succeeded"));
            let msg = if ok {
                format!("Bluetooth {}.", if on { "activado" } else { "desactivado" })
            } else {
                "No se pudo cambiar el estado del adaptador.".to_string()
            };
            (ok, msg)
        }
        Action::Connect => {
            if !read_device(mac, "").paired {
                let out = run_bt(&["pair", mac]).unwrap_or_default();
                if !read_device(mac, "").paired {
                    let last = out.lines().last().unwrap_or("").trim().to_string();
                    return (false, format!("No se pudo emparejar: {}", last));
                }
            }
            let _ = run_bt(&["trust", mac]);
            let out = run_bt(&["connect", mac]).unwrap_or_default();
            if read_device(mac, "").connected {
                (true, "Conectado correctamente.".to_string())
            } else {
                let last = out.lines().last().unwrap_or("").trim().to_string();
                (false, format!("Error al conectar: {}", last))
            }
        }
        Action::Disconnect => {
            let _ = run_bt(&["disconnect", mac]);
            if read_device(mac, "").connected {
                (false, "No se pudo desconectar.".to_string())
            } else {
                (true, "Dispositivo desconectado.".to_string())
            }
        }
        Action::Forget => {
            let _ = run_bt(&["remove", mac]);
            (true, "Dispositivo olvidado.".to_string())
        }
    }
}

// Dispositivos de muestra para la vista previa (sin adaptador Bluetooth)
fn sample_devices() -> Vec<BtDevice> {
    vec![
        BtDevice {
            mac: "4C:87:5D:12:A0:31".into(),
            name: "WH-1000XM4".into(),
            icon: "audio-headset".into(),
            paired: true,
            connected: true,
            rssi: Some(-48),
        },
        BtDevice {
            mac: "E8:6A:64:9B:21:07".into(),
            name: "MX Master 3".into(),
            icon: "input-mouse".into(),
            paired: true,
            connected: false,
            rssi: Some(-62),
        },
        BtDevice {
            mac: "F4:5E:AB:0C:77:E2".into(),
            name: "JBL Flip 5".into(),
            icon: "audio-card".into(),
            paired: false,
            connected: false,
            rssi: Some(-71),
        },
        BtDevice {
            mac: "A0:B1:C2:D3:E4:F5".into(),
            name: "Teclado K380".into(),
            icon: "input-keyboard".into(),
            paired: true,
            connected: false,
            rssi: None,
        },
    ]
}

// ───────────────────────── App ─────────────────────────

impl BluetJaviApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            devices: Vec::new(),
            selected_idx: 0,
            adapter: Adapter::default(),
            dark_mode: true,
            demo_mode: false,
            histories: HashMap::new(),
            signal_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            last_history_tick: Instant::now(),
            last_read_str: Local::now().format("%H:%M:%S").to_string(),
            is_scanning: false,
            is_busy: false,
            is_polling: false,
            status_banner: None,
            rx,
            tx,
        };
        app.apply_egui_visuals(&cc.egui_ctx);
        app.trigger_refresh(&cc.egui_ctx, true);
        app
    }

    fn theme(&self) -> Theme {
        if self.dark_mode {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    fn apply_egui_visuals(&self, ctx: &egui::Context) {
        let t = self.theme();
        let mut visuals = if self.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = t.bg_main;
        visuals.window_fill = t.bg_panel;
        visuals.override_text_color = Some(t.text_primary);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border_dim);
        visuals.selection.bg_fill = t.accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(16, 20, 26));
        ctx.set_visuals(visuals);
    }

    fn selected_device(&self) -> Option<&BtDevice> {
        self.devices.get(self.selected_idx)
    }

    fn select_index(&mut self, idx: usize) {
        if !self.devices.is_empty() {
            // Guarda el historial del dispositivo actual antes de cambiar
            if let Some(cur) = self.devices.get(self.selected_idx) {
                self.histories
                    .insert(cur.mac.clone(), self.signal_history.clone());
            }
            self.selected_idx = idx % self.devices.len();
            self.status_banner = None;
            let dev = &self.devices[self.selected_idx];
            let pct = dev.signal_pct() as f32;
            let seed = if pct == 0.0 && dev.connected {
                60.0
            } else {
                pct
            };
            self.signal_history = self
                .histories
                .get(&dev.mac)
                .cloned()
                .unwrap_or_else(|| VecDeque::from(vec![seed; HISTORY_LEN]));
        }
    }

    // Lee el adaptador y los dispositivos; con `discover_first` hace antes un escaneo
    fn trigger_refresh(&mut self, ctx: &egui::Context, discover_first: bool) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let adapter = query_adapter();
            if !adapter.available {
                let _ = tx.send(BgMessage::Refreshed {
                    adapter,
                    devices: sample_devices(),
                    demo: true,
                });
            } else {
                if discover_first && adapter.powered {
                    discover();
                }
                let devices = list_devices();
                let _ = tx.send(BgMessage::Refreshed {
                    adapter,
                    devices,
                    demo: false,
                });
            }
            ctx_clone.request_repaint();
        });
    }

    fn trigger_poll_selected(&mut self, ctx: &egui::Context) {
        if self.is_polling || self.is_scanning || self.is_busy || self.demo_mode {
            return;
        }
        let Some(dev) = self.selected_device() else {
            return;
        };
        // Poll también cuando está desconectado para detectar reconexiones externas.
        let mac = dev.mac.clone();
        self.is_polling = true;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let info = run_bt(&["info", &mac]).unwrap_or_default();
            let rssi = field(&info, "RSSI")
                .and_then(|v| v.parse::<i16>().ok())
                .or_else(|| read_rssi_dbus(&mac));
            let connected = field(&info, "Connected").as_deref() == Some("yes");
            let paired = field(&info, "Paired").as_deref() == Some("yes");
            let _ = tx.send(BgMessage::DevicePolled {
                mac,
                rssi,
                connected,
                paired,
            });
            ctx_clone.request_repaint();
        });
    }

    fn trigger_action(&mut self, ctx: &egui::Context, action: Action) {
        if self.is_busy {
            return;
        }
        let mac = match action {
            Action::Power(_) => None,
            _ => match self.selected_device() {
                Some(d) => Some(d.mac.clone()),
                None => return,
            },
        };
        self.is_busy = true;
        self.status_banner = Some((true, "Procesando...".to_string()));
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let demo = self.demo_mode;
        thread::spawn(move || {
            let (ok, message) = if demo {
                thread::sleep(Duration::from_millis(500));
                (true, "Acción realizada (vista previa).".to_string())
            } else {
                run_action(action, mac.as_deref().unwrap_or(""))
            };
            let _ = tx.send(BgMessage::ActionDone {
                action,
                ok,
                message,
                mac,
            });
            ctx_clone.request_repaint();
        });
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        let mut refresh = false;
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                BgMessage::Refreshed {
                    adapter,
                    devices,
                    demo,
                } => {
                    let prev_mac = self.selected_device().map(|d| d.mac.clone());
                    // BlueZ deja de informar del RSSI de un dispositivo conectado: conservamos
                    // la última lectura conocida para no mostrar «Sin señal» mientras está conectado
                    let mut devices = devices;
                    for d in devices.iter_mut().filter(|d| d.connected && d.rssi.is_none()) {
                        if let Some(old) = self.devices.iter().find(|o| o.mac == d.mac) {
                            d.rssi = old.rssi;
                        }
                    }
                    self.adapter = adapter;
                    self.devices = devices;
                    self.demo_mode = demo;
                    self.is_scanning = false;
                    self.last_read_str = Local::now().format("%H:%M:%S").to_string();
                    let pos = prev_mac
                        .and_then(|m| self.devices.iter().position(|d| d.mac == m))
                        .unwrap_or(0);
                    self.select_index(pos);
                }
                BgMessage::DevicePolled {
                    mac,
                    rssi,
                    connected,
                    paired,
                } => {
                    self.is_polling = false;
                    if let Some(dev) = self.devices.iter_mut().find(|d| d.mac == mac) {
                        dev.connected = connected;
                        dev.paired = paired;
                        if rssi.is_some() {
                            dev.rssi = rssi;
                        }
                        // Si no llega RSSI, se conserva el último conocido (no se pisa con None).
                    }
                }
                BgMessage::ActionDone {
                    action,
                    ok,
                    message,
                    mac,
                } => {
                    self.is_busy = false;
                    self.status_banner = Some((ok, message));
                    if self.demo_mode {
                        // En vista previa aplicamos el cambio localmente
                        self.apply_demo_action(action, mac.as_deref());
                    } else {
                        refresh = true;
                    }
                }
            }
        }
        if refresh {
            self.trigger_refresh(ctx, false);
        }
    }

    fn apply_demo_action(&mut self, action: Action, mac: Option<&str>) {
        if let Action::Power(on) = action {
            self.adapter.powered = on;
            return;
        }
        for d in self.devices.iter_mut().filter(|d| Some(d.mac.as_str()) == mac) {
            match action {
                Action::Connect => {
                    d.paired = true;
                    d.connected = true;
                }
                Action::Disconnect => d.connected = false,
                Action::Forget => {
                    d.paired = false;
                    d.connected = false;
                }
                Action::Power(_) => {}
            }
        }
    }

    fn live_signal_pct(&self, dev: &BtDevice) -> u8 {
        if let Some(&v) = self.histories.get(&dev.mac).and_then(|h| h.back()) {
            if dev.connected || dev.rssi.is_some() || v > 0.0 {
                return v.round().clamp(0.0, 100.0) as u8;
            }
        }
        if let Some(sel) = self.selected_device() {
            if sel.mac == dev.mac {
                if let Some(&v) = self.signal_history.back() {
                    if dev.connected || dev.rssi.is_some() || v > 0.0 {
                        return v.round().clamp(0.0, 100.0) as u8;
                    }
                }
            }
        }
        dev.signal_pct()
    }

    // Historial de intensidad del dispositivo seleccionado, cada segundo
    fn tick_history(&mut self) -> bool {
        if self.last_history_tick.elapsed() >= Duration::from_secs(1) {
            if let Some(d) = self.selected_device().cloned() {
                let has_rssi = d.rssi.is_some();
                let base = if has_rssi {
                    d.signal_pct() as f32
                } else if d.connected {
                    // BlueZ no expone RSSI conectado: mantenemos una referencia estable viva
                    let last = self.signal_history.back().copied().unwrap_or(60.0);
                    if last <= 0.0 { 60.0 } else { last }
                } else {
                    0.0
                };
                let jitter = if d.connected && (!has_rssi || self.demo_mode) {
                    ((Local::now().timestamp_subsec_millis() % 7) as f32 - 3.0) * 0.8
                } else {
                    0.0
                };
                let v = (base + jitter).clamp(0.0, 100.0);
                if self.signal_history.len() >= HISTORY_LEN {
                    self.signal_history.pop_front();
                }
                self.signal_history.push_back(v);
                self.histories.insert(d.mac, self.signal_history.clone());
            }
            self.last_read_str = Local::now().format("%H:%M:%S").to_string();
            self.last_history_tick = Instant::now();
            return true;
        }
        false
    }

    // Gráfico de intensidad del dispositivo seleccionado
    fn draw_signal_history(&self, ui: &mut egui::Ui, t: &Theme, dev: &BtDevice) {
        let desired = Vec2::new(ui.available_width(), 112.0);
        let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(rect, Rounding::same(3.0), t.bg_chart_box);
        p.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, t.border_dim));

        let chart = rect.shrink2(Vec2::new(14.0, 24.0));
        for i in 1..4 {
            let y = chart.top() + chart.height() * i as f32 / 4.0;
            p.line_segment(
                [Pos2::new(chart.left(), y), Pos2::new(chart.right(), y)],
                Stroke::new(1.0_f32, t.border_dim),
            );
        }

        let pct = self.live_signal_pct(dev);
        let accent = if pct < 35 { t.alert } else { t.accent };
        if self.signal_history.len() > 1 {
            let pts: Vec<Pos2> = self
                .signal_history
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let x = chart.left()
                        + (i as f32 / (self.signal_history.len() - 1) as f32) * chart.width();
                    let y = chart.bottom() - (v.clamp(0.0, 100.0) / 100.0) * chart.height();
                    Pos2::new(x, y)
                })
                .collect();
            p.add(Shape::line(pts.clone(), Stroke::new(2.2_f32, accent)));
            if let Some(&last) = pts.last() {
                p.circle_filled(last, 4.0, t.chart_value);
                p.circle_stroke(last, 6.0, Stroke::new(1.5_f32, accent));
            }
        }

        let quality = if dev.rssi.is_none() && dev.connected {
            ""
        } else if dev.rssi.is_none() {
            "Sin señal (fuera de alcance)"
        } else if pct >= 75 {
            "Señal excelente"
        } else if pct >= 45 {
            "Señal buena"
        } else {
            "Señal débil"
        };
        p.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 14.0),
            Align2::LEFT_CENTER,
            format!("Intensidad y estabilidad de señal · {}", quality),
            FontId::proportional(11.5),
            t.text_muted,
        );
        let value = match dev.rssi {
            Some(r) => format!("{} dBm ({}%)", r, pct),
            None if dev.connected => format!("{}%", pct),
            None => "—".to_string(),
        };
        p.text(
            Pos2::new(rect.right() - 14.0, rect.top() + 14.0),
            Align2::RIGHT_CENTER,
            value,
            FontId::monospace(13.5),
            t.chart_value,
        );
    }

    // Miniatura de barras de intensidad en la columna izquierda
    fn draw_signal_bars(&self, painter: &egui::Painter, rect: Rect, dev: &BtDevice) {
        painter.rect_filled(rect, Rounding::same(2.0), MINI_THUMB_BG);
        painter.rect_stroke(
            rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, Color32::from_rgb(54, 64, 76)),
        );
        let pct = self.live_signal_pct(dev);
        let active_col = if pct < 35 { MINI_ALERT } else { MINI_ORANGE };
        let inactive_col = Color32::from_rgb(48, 58, 70);
        let bars = 4;
        let gap = 3.0;
        let bw = (rect.width() - 12.0 - gap * (bars - 1) as f32) / bars as f32;
        let filled = if dev.rssi.is_none() && !dev.connected {
            0
        } else {
            ((pct as f32 / 100.0) * bars as f32).ceil() as usize
        };
        for i in 0..bars {
            let h = rect.height() * (0.35 + 0.65 * i as f32 / (bars - 1) as f32) - 8.0;
            let x0 = rect.left() + 6.0 + i as f32 * (bw + gap);
            let bar = Rect::from_min_max(
                Pos2::new(x0, rect.bottom() - 6.0 - h),
                Pos2::new(x0 + bw, rect.bottom() - 6.0),
            );
            let col = if i < filled { active_col } else { inactive_col };
            painter.rect_filled(bar, Rounding::same(1.0), col);
        }
        if dev.rssi.is_none() && dev.connected {
            painter.text(
                Pos2::new(rect.center().x, rect.top() + 7.0),
                Align2::CENTER_CENTER,
                "",
                FontId::monospace(8.5),
                Color32::from_rgb(170, 180, 194),
            );
        }
    }
}

impl eframe::App for BluetJaviApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background(ctx);

        let mut theme_changed = false;
        let mut scan_requested = false;

        // Navegación y atajos de teclado (no hay campos de texto en esta vista)
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowDown) && !self.devices.is_empty() {
                let next = (self.selected_idx + 1) % self.devices.len();
                self.select_index(next);
            }
            if i.key_pressed(egui::Key::ArrowUp) && !self.devices.is_empty() {
                let prev = (self.selected_idx + self.devices.len() - 1) % self.devices.len();
                self.select_index(prev);
            }
            if i.key_pressed(egui::Key::T) {
                self.dark_mode = !self.dark_mode;
                theme_changed = true;
            }
            if i.key_pressed(egui::Key::R) {
                scan_requested = true;
            }
        });

        if theme_changed {
            self.apply_egui_visuals(ctx);
        }
        if scan_requested {
            self.trigger_refresh(ctx, true);
        }
        let ticked = self.tick_history();
        if ticked {
            // Justo tras registrar una muestra, refrescamos la señal real del dispositivo conectado
            self.trigger_poll_selected(ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(450));

        let t = self.theme();
        let wide = ctx.screen_rect().width();
        // Ancho adaptable: ~42% de la ventana, entre 300 y 405 px
        let side_w = (wide * 0.42).clamp(300.0, 405.0);

        let mut power_requested = None;
        let mut action_request = None;
        let mut select_request = None;
        let mut scan_button = false;

        // --- 1. BARRA SUPERIOR ---
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(t.bg_top_bar)
                    .inner_margin(egui::Margin::symmetric(22.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        4.5,
                        if self.adapter.powered { t.accent_deep } else { t.alert },
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("bluetJavi")
                            .font(FontId::proportional(18.0))
                            .strong()
                            .color(t.top_bar_text),
                    );
                    // El subtítulo solo se muestra si la ventana tiene ancho suficiente
                    if wide >= 820.0 {
                        ui.add_space(8.0);
                        let subtitle = if self.demo_mode {
                            "· Vista previa (sin adaptador Bluetooth)"
                        } else {
                            "· Gestor de dispositivos Bluetooth"
                        };
                        ui.label(
                            egui::RichText::new(subtitle)
                                .font(FontId::proportional(12.5))
                                .color(t.top_bar_muted),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(&self.last_read_str)
                                .font(FontId::monospace(13.0))
                                .color(t.top_bar_muted),
                        );
                        ui.add_space(14.0);

                        let theme_label = if self.dark_mode {
                            "☀ Modo Claro"
                        } else {
                            "🌙 Modo Oscuro"
                        };
                        if ui.add(top_button(theme_label, t.top_bar_muted, false)).clicked() {
                            self.dark_mode = !self.dark_mode;
                            self.apply_egui_visuals(ctx);
                        }
                        ui.add_space(8.0);

                        let scan_label = if self.is_scanning {
                            "Buscando..."
                        } else {
                            "⟳ Buscar"
                        };
                        if ui
                            .add_enabled(!self.is_scanning, top_button(scan_label, t.accent, false))
                            .clicked()
                        {
                            scan_button = true;
                        }
                        ui.add_space(8.0);

                        if self.adapter.available {
                            let pwr_label = if self.adapter.powered {
                                "Bluetooth: ON"
                            } else {
                                "Bluetooth: OFF"
                            };
                            if ui
                                .add_enabled(!self.is_busy, top_button(pwr_label, t.accent, self.adapter.powered))
                                .clicked()
                            {
                                power_requested = Some(!self.adapter.powered);
                            }
                        }
                    });
                });
            });

        // --- 2. BARRA INFERIOR ---
        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(
                egui::Frame::none()
                    .fill(t.bg_main)
                    .inner_margin(egui::Margin::symmetric(22.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    hint(ui, &t, "[↑ / ↓]", "Elegir dispositivo");
                    hint(ui, &t, "[R]", "Buscar");
                    hint(ui, &t, "[T]", "Modo claro / oscuro");
                    let adapter_txt = if self.adapter.available {
                        format!("Adaptador: {}", self.adapter.name)
                    } else {
                        "Sin adaptador".to_string()
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(adapter_txt)
                                .font(FontId::monospace(11.0))
                                .color(t.text_muted),
                        );
                    });
                });
            });

        // --- 3. COLUMNA IZQUIERDA (DISPOSITIVOS) ---
        egui::SidePanel::left("left_devices")
            .exact_width(side_w)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(t.bg_main)
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("DISPOSITIVOS")
                        .font(FontId::proportional(11.5))
                        .strong()
                        .color(t.text_muted),
                );
                ui.add_space(10.0);

                if self.devices.is_empty() {
                    ui.label(
                        egui::RichText::new("No hay dispositivos. Pulsa «Buscar».")
                            .font(FontId::proportional(12.5))
                            .color(t.text_muted),
                    );
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for idx in 0..self.devices.len() {
                            let dev = self.devices[idx].clone();
                            let is_sel = self.selected_idx == idx;
                            let card_size = Vec2::new(ui.available_width(), 86.0);
                            let (rect, resp) = ui.allocate_exact_size(card_size, Sense::click());
                            if resp.clicked() {
                                select_request = Some(idx);
                            }

                            let bg = if is_sel {
                                CARD_SELECTED_BG
                            } else if resp.hovered() {
                                t.bg_card_hover
                            } else {
                                t.bg_card_idle
                            };
                            let title_col = if is_sel { t.selected_text } else { t.text_primary };
                            let sub_col = if is_sel { t.selected_subtext } else { t.text_muted };
                            let p = ui.painter().clone();
                            p.rect_filled(rect, Rounding::same(2.0), bg);
                            if is_sel {
                                p.rect_stroke(rect, Rounding::same(1.5), Stroke::new(2.2_f32, t.selected_border));
                                p.rect_stroke(
                                    rect.shrink(3.5),
                                    Rounding::same(0.5),
                                    Stroke::new(1.0_f32, t.selected_border_inner),
                                );
                            } else {
                                p.rect_stroke(rect, Rounding::same(2.0), Stroke::new(1.0_f32, t.border_dim));
                            }

                            // En tarjetas estrechas la miniatura se reduce y se oculta la descripción
                            let compact = rect.width() < 330.0;
                            let (thumb_pad, thumb_size) = if compact {
                                (10.0, Vec2::new(56.0, 42.0))
                            } else {
                                (14.0, Vec2::new(78.0, 58.0))
                            };
                            let thumb_rect = Rect::from_min_size(
                                Pos2::new(rect.left() + thumb_pad, rect.top() + thumb_pad),
                                thumb_size,
                            );
                            self.draw_signal_bars(&p, thumb_rect, &dev);

                            let badge_rect = Rect::from_min_size(
                                Pos2::new(thumb_rect.left() + 4.0, thumb_rect.top() + 4.0),
                                Vec2::new(24.0, 15.0),
                            );
                            p.rect_filled(badge_rect, Rounding::same(1.5), t.accent);
                            p.text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                format!("{:02}", idx + 1),
                                FontId::monospace(10.0),
                                Color32::from_rgb(16, 20, 26),
                            );

                            let text_x = thumb_rect.right() + 14.0;
                            p.text(
                                Pos2::new(text_x, rect.top() + 20.0),
                                Align2::LEFT_CENTER,
                                dev.kind_label().to_uppercase(),
                                FontId::monospace(10.5),
                                if is_sel { t.accent_deep } else { t.accent },
                            );
                            let pct_txt = match dev.rssi {
                                Some(_) => format!("{}%", self.live_signal_pct(&dev)),
                                None if dev.connected => format!("~{}%", self.live_signal_pct(&dev)),
                                None => "—".to_string(),
                            };
                            p.text(
                                Pos2::new(rect.right() - 14.0, rect.top() + 20.0),
                                Align2::RIGHT_CENTER,
                                pct_txt,
                                FontId::monospace(13.5),
                                title_col,
                            );
                            p.text(
                                Pos2::new(text_x, rect.top() + 42.0),
                                Align2::LEFT_CENTER,
                                &dev.name,
                                FontId::proportional(if compact { 13.5 } else { 15.5 }),
                                title_col,
                            );
                            if !compact {
                                p.text(
                                    Pos2::new(text_x, rect.top() + 64.0),
                                    Align2::LEFT_CENTER,
                                    dev.status_label(),
                                    FontId::proportional(11.5),
                                    sub_col,
                                );
                            }

                            ui.add_space(10.0);
                        }
                    });
            });
        if let Some(idx) = select_request {
            self.select_index(idx);
        }
        if scan_button {
            self.trigger_refresh(ctx, true);
        }

        // --- 4. PANEL DE DETALLE ---
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(t.bg_main)
                    .inner_margin(egui::Margin {
                        left: 4.0,
                        right: 18.0,
                        top: 18.0,
                        bottom: 18.0,
                    }),
            )
            .show(ctx, |ui| {
                let Some(dev) = self.selected_device().cloned() else {
                    return;
                };

                egui::Frame::none()
                    .fill(t.bg_panel)
                    .stroke(Stroke::new(1.0_f32, t.border_dim))
                    .inner_margin(egui::Margin::same(22.0))
                    .rounding(Rounding::same(3.0))
                    .show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&dev.name)
                                        .font(FontId::proportional(24.0))
                                        .strong()
                                        .color(t.text_primary),
                                );
                                ui.add_space(6.0);

                                ui.horizontal_wrapped(|ui| {
                                    let (pill, pill_bg) = if dev.connected {
                                        ("CONECTADO", t.accent)
                                    } else if dev.paired {
                                        ("EMPAREJADO", t.accent_deep)
                                    } else {
                                        ("NO EMPAREJADO", t.border_dim)
                                    };
                                    egui::Frame::none()
                                        .fill(pill_bg)
                                        .inner_margin(egui::Margin::symmetric(10.0, 3.0))
                                        .rounding(Rounding::same(2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{}   {:02}", pill, self.selected_idx + 1))
                                                    .font(FontId::monospace(11.0))
                                                    .strong()
                                                    .color(Color32::from_rgb(16, 20, 26)),
                                            );
                                        });
                                    ui.label(
                                        egui::RichText::new(format!("{} · {}", dev.kind_label(), dev.mac))
                                            .font(FontId::proportional(12.5))
                                            .color(t.text_muted),
                                    );
                                });

                                ui.add_space(14.0);
                                self.draw_signal_history(ui, &t, &dev);
                                ui.add_space(14.0);

                                ui.label(
                                    egui::RichText::new("CONEXIÓN")
                                        .font(FontId::proportional(11.5))
                                        .strong()
                                        .color(t.text_muted),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    let connect_btn = egui::Button::new(
                                        egui::RichText::new("Conectar")
                                            .font(FontId::proportional(13.0))
                                            .strong()
                                            .color(Color32::from_rgb(16, 20, 26)),
                                    )
                                    .fill(t.accent)
                                    .min_size(Vec2::new(150.0, 30.0))
                                    .rounding(Rounding::same(3.0));
                                    if ui
                                        .add_enabled(!self.is_busy && !dev.connected && (dev.rssi.is_some() || dev.paired), connect_btn)
                                        .clicked()
                                    {
                                        action_request = Some(Action::Connect);
                                    }

                                    if dev.connected {
                                        let disc_btn = egui::Button::new(
                                            egui::RichText::new("Desconectar")
                                                .font(FontId::proportional(12.5))
                                                .color(Color32::WHITE),
                                        )
                                        .fill(t.alert)
                                        .min_size(Vec2::new(120.0, 30.0))
                                        .rounding(Rounding::same(3.0));
                                        if ui.add_enabled(!self.is_busy, disc_btn).clicked() {
                                            action_request = Some(Action::Disconnect);
                                        }
                                    }

                                    if dev.paired {
                                        let forget_btn = egui::Button::new(
                                            egui::RichText::new("Olvidar")
                                                .font(FontId::proportional(12.0))
                                                .color(t.text_muted),
                                        )
                                        .fill(t.bg_panel)
                                        .stroke(Stroke::new(1.0_f32, t.border_dim))
                                        .min_size(Vec2::new(100.0, 30.0))
                                        .rounding(Rounding::same(3.0));
                                        if ui.add_enabled(!self.is_busy, forget_btn).clicked() {
                                            action_request = Some(Action::Forget);
                                        }
                                    }
                                });

                                if let Some((ok, msg)) = &self.status_banner {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .font(FontId::proportional(12.5))
                                            .strong()
                                            .color(if *ok { t.accent_deep } else { t.alert }),
                                    );
                                }

                                ui.add_space(14.0);
                                info_row(ui, &t, "ESTADO", dev.status_label());
                                info_row(ui, &t, "TIPO", dev.kind_label());
                                info_row(ui, &t, "DIRECCIÓN", &dev.mac);
                                let pct = self.live_signal_pct(&dev);
                                let rssi_txt = match dev.rssi {
                                    Some(r) => format!("{} dBm ({}%)", r, pct),
                                    None if dev.connected => format!("{}% estimado", pct),
                                    None => "No visible ahora".to_string(),
                                };
                                info_row(ui, &t, "SEÑAL", &rssi_txt);
                            });
                    });
            });

        if let Some(action) = action_request {
            self.trigger_action(ctx, action);
        }
        if let Some(on) = power_requested {
            self.trigger_action(ctx, Action::Power(on));
        }
    }
}

// Botón de la barra superior: contorno del color indicado, relleno si está activo
fn top_button(label: &str, color: Color32, active: bool) -> egui::Button<'static> {
    let text_col = if active { Color32::from_rgb(16, 20, 26) } else { color };
    let fill = if active { color } else { Color32::TRANSPARENT };
    egui::Button::new(
        egui::RichText::new(label.to_string())
            .font(FontId::proportional(12.0))
            .strong()
            .color(text_col),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0_f32, color))
    .rounding(Rounding::same(3.0))
}

fn hint(ui: &mut egui::Ui, t: &Theme, key: &str, text: &str) {
    ui.label(
        egui::RichText::new(key)
            .font(FontId::monospace(11.5))
            .strong()
            .color(t.accent_deep),
    );
    ui.label(
        egui::RichText::new(text)
            .font(FontId::proportional(12.0))
            .color(t.text_muted),
    );
    ui.add_space(12.0);
}

fn info_row(ui: &mut egui::Ui, t: &Theme, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(FontId::proportional(11.5))
                .strong()
                .color(t.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .font(FontId::proportional(13.0))
                    .color(t.text_primary),
            );
        });
    });
    ui.separator();
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        // Sin vsync: en Wayland, si la ventana está en otro escritorio virtual el
        // swap de OpenGL se bloquea y el bucle de eventos se queda parado.
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 690.0])
            .with_min_inner_size([900.0, 590.0])
            .with_title("bluetJavi — Gestor Bluetooth"),
        ..Default::default()
    };

    eframe::run_native(
        "bluetJavi",
        options,
        Box::new(|cc| Ok(Box::new(BluetJaviApp::new(cc)))),
    )
}
