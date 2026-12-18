//! Arayüz: tek pencere. Üstte canlı ekran önizlemesi, altta kip ve kaydırıcılar
//! ya da ayarlar. Her tıklama durumu anında değiştirir, görünüm yumuşakça izler.

use std::time::Instant;

use windows::Win32::Foundation::HWND;

use crate::config::{kelvin, Config, Mode, Zone, ORDERS};
use crate::engine::{hsv, shared, Link};
use crate::gfx::{rect, Align, Font, Gfx, Rect, Rgba};

pub const W: f32 = 380.0;
pub const H: f32 = 520.0;
/// Pencerenin sürüklendiği üst şerit ve sağındaki düğmelerin başladığı yer.
pub const HEADER: f32 = 56.0;
pub const BUTTONS_X: f32 = W - 92.0;

const BG: Rgba = Rgba(0.075, 0.078, 0.090, 1.0);
const SCREEN: Rgba = Rgba(0.043, 0.047, 0.055, 1.0);
const TEXT: Rgba = Rgba(0.95, 0.95, 0.96, 1.0);
const DIM: Rgba = Rgba(0.60, 0.61, 0.65, 1.0);
const WARN: Rgba = Rgba(1.0, 0.72, 0.42, 1.0);
const LINE: Rgba = Rgba(1.0, 1.0, 1.0, 0.08);

const PAD: f32 = 24.0;
const INNER: f32 = W - 2.0 * PAD;
const GEAR: Rect = rect(W - 84.0, 14.0, 32.0, 32.0);
const CLOSE: Rect = rect(W - 48.0, 14.0, 32.0, 32.0);
const MON: Rect = rect(58.0, 92.0, 264.0, 148.0);
const TABS: Rect = rect(PAD, 280.0, INNER, 38.0);
const ROWS_Y: f32 = 336.0;
const ROW_H: f32 = 56.0;
const SET_Y: f32 = 274.0;
const SET_H: f32 = 38.0;
const SMALL_TRACK: Rect = rect(W - PAD - 156.0, 0.0, 100.0, 4.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    None,
    Gear,
    Close,
    Power,
    Tab(usize),
    Slider(usize),
    Step(usize, i32),
    Temp,
    Toggle(usize),
}

pub enum Action {
    None,
    Hide,
    Autostart(bool),
}

/// Hedefine üstel olarak yaklaşan değer.
#[derive(Clone, Copy)]
struct Anim {
    v: f32,
    to: f32,
}

impl Anim {
    fn at(v: f32) -> Anim {
        Anim { v, to: v }
    }
    fn step(&mut self, dt: f32, rate: f32) -> bool {
        let d = self.to - self.v;
        if d == 0.0 {
            return false;
        }
        self.v = if d.abs() < 0.001 { self.to } else { self.v + d * (1.0 - (-dt * rate).exp()) };
        true
    }
}

pub struct Ui {
    pub cfg: Config,
    hwnd: HWND,
    gfx: Option<Gfx>,
    size: (u32, u32, f32),
    leds: Vec<[f32; 3]>,
    link: Link,
    seq: u64,
    last: Instant,
    dirty: bool,
    hover: Hit,
    press: Hit,
    settings: bool,
    autostart: bool,
    ports: Vec<String>,
    monitors: usize,
    page: Anim,
    rows: Anim,
    tab: Anim,
    power: Anim,
    push: Anim,
    sliders: [Anim; 3],
    temp: Anim,
    toggles: [Anim; 2],
    accent: [Anim; 3],
}

impl Ui {
    pub fn new(hwnd: HWND, cfg: Config, size: (u32, u32, f32), autostart: bool) -> Ui {
        let mut ui = Ui {
            hwnd,
            gfx: None,
            size,
            leds: Vec::new(),
            link: Link::Connecting,
            seq: u64::MAX,
            last: Instant::now(),
            dirty: true,
            hover: Hit::None,
            press: Hit::None,
            settings: false,
            autostart,
            ports: Vec::new(),
            monitors: 1,
            page: Anim::at(0.0),
            rows: Anim::at(1.0),
            tab: Anim::at(cfg.mode as usize as f32),
            power: Anim::at(cfg.on as u8 as f32),
            push: Anim::at(0.0),
            sliders: [Anim::at(0.0); 3],
            temp: Anim::at(cfg.temp),
            toggles: [Anim::at(cfg.skip_bars as u8 as f32), Anim::at(autostart as u8 as f32)],
            accent: [Anim::at(0.8); 3],
            cfg,
        };
        for i in 0..3 {
            ui.sliders[i] = Anim::at(*ui.slot(i).1);
        }
        ui
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub fn resize(&mut self, size: (u32, u32, f32)) {
        self.size = size;
        if self.gfx.as_ref().is_some_and(|g| g.resize(size.0, size.1, size.2).is_err()) {
            self.gfx = None;
        }
        self.dirty = true;
    }

    /// Kipin `i`. kaydırıcısı: adı ve değeri.
    fn slot(&mut self, i: usize) -> (&'static str, &mut f32) {
        let c = &mut self.cfg;
        match (c.mode, i) {
            (_, 0) => ("Parlaklık", &mut c.bright),
            (Mode::Screen, 1) => ("Yumuşaklık", &mut c.smooth),
            (Mode::Screen, _) => ("Canlılık", &mut c.vivid),
            (Mode::Color, 1) => ("Renk", &mut c.hue),
            (Mode::Color, _) => ("Doygunluk", &mut c.sat),
            (Mode::Flow, 1) => ("Hız", &mut c.speed),
            (Mode::Flow, _) => ("Renk çeşidi", &mut c.spread),
        }
    }

    fn track(i: usize) -> Rect {
        rect(PAD, ROWS_Y + i as f32 * ROW_H + 31.0, INNER, 6.0)
    }

    fn step_rects(row: usize) -> (Rect, Rect) {
        let y = SET_Y + row as f32 * SET_H + 4.0;
        (rect(W - PAD - 142.0, y, 30.0, 30.0), rect(W - PAD - 30.0, y, 30.0, 30.0))
    }

    fn hit(&self, p: (f32, f32)) -> Hit {
        if CLOSE.has(p) {
            return Hit::Close;
        }
        if GEAR.has(p) {
            return Hit::Gear;
        }
        if MON.has(p) {
            return Hit::Power;
        }
        if self.settings {
            for row in 0..3 {
                let (a, b) = Ui::step_rects(row);
                if a.has(p) {
                    return Hit::Step(row, -1);
                }
                if b.has(p) {
                    return Hit::Step(row, 1);
                }
            }
            let row = |r: usize| rect(PAD, SET_Y + r as f32 * SET_H, INNER, SET_H);
            if row(3).has(p) && p.0 > SMALL_TRACK.x - 10.0 {
                return Hit::Temp;
            }
            return match (4..6).find(|r| row(*r).has(p)) {
                Some(r) => Hit::Toggle(r - 4),
                None => Hit::None,
            };
        }
        if TABS.has(p) {
            return Hit::Tab((((p.0 - TABS.x) / (TABS.w / 3.0)) as usize).min(2));
        }
        (0..3).find(|i| Ui::track(*i).grow(12.0).has(p)).map_or(Hit::None, Hit::Slider)
    }

    /// Değişikliği motora hemen bildirir.
    fn apply(&mut self) {
        shared().cfg.clone_from(&self.cfg);
        self.dirty = true;
    }

    pub fn toggle_power(&mut self) {
        self.cfg.on = !self.cfg.on;
        self.power.to = self.cfg.on as u8 as f32;
        self.apply();
        self.cfg.save();
    }

    pub fn mouse_down(&mut self, p: (f32, f32)) -> Action {
        self.press = self.hit(p);
        self.hover = self.press;
        self.push = Anim { v: 0.0, to: 1.0 };
        self.dirty = true;
        match self.press {
            Hit::Gear => {
                self.settings = !self.settings;
                self.page.to = self.settings as u8 as f32;
                if self.settings {
                    self.ports = crate::serial::ports();
                    self.monitors = crate::capture::outputs().len().max(1);
                }
            }
            Hit::Power => self.toggle_power(),
            Hit::Tab(i) => {
                let mode = [Mode::Screen, Mode::Color, Mode::Flow][i];
                if mode != self.cfg.mode {
                    self.cfg.mode = mode;
                    self.tab.to = i as f32;
                    self.rows = Anim { v: 0.0, to: 1.0 };
                    for s in 0..3 {
                        self.sliders[s].to = *self.slot(s).1;
                    }
                    self.apply();
                }
            }
            Hit::Slider(_) | Hit::Temp => self.drag(p.0),
            Hit::Step(row, d) => {
                let cycle = |i: usize, n: usize| (i as i32 + d).rem_euclid(n as i32) as usize;
                match row {
                    0 if !self.ports.is_empty() => {
                        let i = self.ports.iter().position(|p| *p == self.cfg.port);
                        self.cfg.port = self.ports[i.map_or(0, |i| cycle(i, self.ports.len()))].clone();
                    }
                    1 => self.cfg.order = cycle(self.cfg.order, ORDERS.len()),
                    2 => self.cfg.monitor = cycle(self.cfg.monitor.min(self.monitors - 1), self.monitors),
                    _ => {}
                }
                self.apply();
            }
            Hit::Toggle(0) => {
                self.cfg.skip_bars = !self.cfg.skip_bars;
                self.toggles[0].to = self.cfg.skip_bars as u8 as f32;
                self.apply();
            }
            Hit::Toggle(_) => {
                self.autostart = !self.autostart;
                self.toggles[1].to = self.autostart as u8 as f32;
                return Action::Autostart(self.autostart);
            }
            Hit::Close | Hit::None => {}
        }
        Action::None
    }

    fn drag(&mut self, x: f32) {
        match self.press {
            Hit::Slider(i) => {
                let t = Ui::track(i);
                let v = ((x - t.x) / t.w).clamp(0.0, 1.0);
                *self.slot(i).1 = v;
                self.sliders[i].to = v;
            }
            Hit::Temp => {
                self.cfg.temp = ((x - SMALL_TRACK.x) / SMALL_TRACK.w).clamp(0.0, 1.0);
                self.temp.to = self.cfg.temp;
            }
            _ => return,
        }
        self.apply();
    }

    pub fn mouse_move(&mut self, p: (f32, f32)) {
        if self.press != Hit::None {
            return self.drag(p.0);
        }
        let h = self.hit(p);
        if h != self.hover {
            self.hover = h;
            self.dirty = true;
        }
    }

    pub fn mouse_leave(&mut self) {
        self.hover = Hit::None;
        self.dirty = true;
    }

    pub fn mouse_up(&mut self, p: (f32, f32)) -> Action {
        let pressed = std::mem::replace(&mut self.press, Hit::None);
        self.push.to = 0.0;
        self.dirty = true;
        if pressed != Hit::None {
            self.cfg.save();
        }
        if pressed == Hit::Close && CLOSE.has(p) {
            return Action::Hide;
        }
        Action::None
    }

    pub fn wheel(&mut self, p: (f32, f32), notches: f32) {
        if let (Hit::Slider(i), Hit::None) = (self.hit(p), self.press) {
            let v = self.slot(i).1;
            *v = (*v + notches * 0.05).clamp(0.0, 1.0);
            self.sliders[i].to = *v;
            self.apply();
            self.cfg.save();
        }
    }

    /// Gerekiyorsa bir kare çizer; çizdiyse `true`.
    pub fn frame(&mut self) -> bool {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        {
            let s = shared();
            if s.seq != self.seq {
                self.seq = s.seq;
                self.leds.clone_from(&s.leds);
                self.link = s.link;
                self.dirty = true;
            }
        }
        // Vurgu rengi ışığın kendisinden gelir; okunur kalsın diye açılır.
        let mut sum = [0.0f32; 3];
        for l in &self.leds {
            (0..3).for_each(|i| sum[i] += l[i] / self.leds.len() as f32);
        }
        let top = sum.iter().cloned().fold(0.0, f32::max);
        for i in 0..3 {
            self.accent[i].to = if top > 0.02 { 0.3 + 0.7 * sum[i] / top } else { 0.62 };
        }

        let mut moving = self.dirty;
        for (a, rate) in [
            (&mut self.page, 16.0),
            (&mut self.rows, 14.0),
            (&mut self.tab, 20.0),
            (&mut self.power, 12.0),
            (&mut self.push, 30.0),
            (&mut self.temp, 32.0),
        ] {
            moving |= a.step(dt, rate);
        }
        self.sliders.iter_mut().for_each(|a| moving |= a.step(dt, 32.0));
        self.toggles.iter_mut().for_each(|a| moving |= a.step(dt, 20.0));
        self.accent.iter_mut().for_each(|a| moving |= a.step(dt, 6.0));
        if !moving {
            return false;
        }
        self.dirty = false;

        let mut gfx = match self.gfx.take() {
            Some(g) => g,
            None => match Gfx::new(self.hwnd, self.size.0, self.size.1, self.size.2) {
                Ok(g) => g,
                Err(_) => {
                    self.dirty = true;
                    return false; // ekran kartı sıfırlanıyor olabilir, yeniden denenir
                }
            },
        };
        gfx.begin();
        self.draw(&mut gfx);
        if gfx.end().is_ok() {
            self.gfx = Some(gfx);
        } else {
            self.dirty = true;
        }
        true
    }

    fn pressed(&self, h: Hit) -> f32 {
        if self.press == h {
            self.push.v
        } else {
            0.0
        }
    }

    fn icon_button(&self, g: &Gfx, r: Rect, h: Hit, glyph: &str, on: bool) {
        let lit = self.hover == h || on;
        if lit {
            g.fill(r.grow(-2.0 * self.pressed(h)), 10.0, LINE);
        }
        g.text(glyph, r, Font::Icon, Align::Center, if lit { TEXT } else { DIM });
    }

    fn draw(&mut self, g: &mut Gfx) {
        let accent = Rgba(self.accent[0].v, self.accent[1].v, self.accent[2].v, 1.0);
        g.alpha = 1.0;
        g.fill(rect(0.0, 0.0, W, H), 18.0, BG);

        self.draw_monitor(g);

        g.text("Hale", rect(PAD, 10.0, 120.0, 22.0), Font::Title, Align::Left, TEXT);
        let port = &self.cfg.port;
        let (status, color) = match self.link {
            Link::Ready => (format!("{port} bağlı"), DIM),
            Link::Connecting => (format!("{port} açılıyor"), DIM),
            Link::Busy => (format!("{port} dolu, Prismatik açıksa kapat"), WARN),
            Link::Missing => (format!("{port} bulunamadı, kabloyu kontrol et"), WARN),
            Link::Failed => (format!("{port} yanıt vermiyor, yeniden deneniyor"), WARN),
        };
        g.text(&status, rect(PAD, 32.0, 260.0, 18.0), Font::Small, Align::Left, color);
        self.icon_button(g, GEAR, Hit::Gear, "\u{E713}", self.settings);
        self.icon_button(g, CLOSE, Hit::Close, "\u{E8BB}", false);

        // İki sayfa birbirinin içinden geçer.
        let p = self.page.v;
        if p < 0.5 {
            g.alpha = 1.0 - 2.0 * p;
            self.draw_controls(g, accent, -16.0 * p);
        } else {
            g.alpha = 2.0 * p - 1.0;
            self.draw_settings(g, accent, 16.0 * (1.0 - p));
        }
        g.alpha = 1.0;
        g.stroke(rect(0.0, 0.0, W, H), 18.0, LINE);
    }

    fn draw_monitor(&self, g: &Gfx) {
        for pass in 0..2 {
            for (z, c) in self.cfg.zones.iter().zip(&self.leds) {
                let (x, y, upright) = place(z);
                let peak = c.iter().cloned().fold(0.0, f32::max);
                if pass == 0 {
                    if peak > 0.004 {
                        let full = c.map(|v| v / peak);
                        g.glow(x, y, 46.0, Rgba::rgb(full).a(0.5 * peak));
                    }
                } else {
                    let (w, h) = if upright { (3.0, 6.0) } else { (6.0, 3.0) };
                    let r = rect(x - w / 2.0, y - h / 2.0, w, h);
                    g.fill(r, 1.5, Rgba(1.0, 1.0, 1.0, 0.10));
                    g.fill(r, 1.5, Rgba::rgb(c.map(|v| v + 0.25 * peak)).a(peak.sqrt()));
                }
            }
        }
        g.fill(MON, 10.0, SCREEN);
        g.stroke(MON, 10.0, LINE);

        let on = self.power.v;
        let (cx, cy) = (MON.x + MON.w / 2.0, MON.y + MON.h / 2.0 - 10.0);
        let r = 28.0 - 2.5 * self.pressed(Hit::Power);
        let hover = if self.hover == Hit::Power { 0.05 } else { 0.0 };
        g.circle(cx, cy, r, Rgba(1.0, 1.0, 1.0, 0.07 + hover + on * 0.86));
        let ink = 0.62 - 0.55 * on;
        g.text(
            "\u{E7E8}",
            rect(cx - 28.0, cy - 28.0, 56.0, 56.0),
            Font::Power,
            Align::Center,
            Rgba(ink, ink, ink + 0.01, 1.0),
        );
        let label = if self.cfg.on { "Açık" } else { "Kapalı" };
        g.text(label, rect(MON.x, cy + 36.0, MON.w, 20.0), Font::Small, Align::Center, DIM);
    }

    fn slider(&self, g: &Gfx, t: Rect, v: f32, grab: f32, accent: Rgba, stops: Option<&[(f32, Rgba)]>) {
        let r = t.h / 2.0;
        match stops {
            Some(s) => g.gradient(t, r, s),
            None => {
                g.fill(t, r, Rgba(1.0, 1.0, 1.0, 0.10));
                g.fill(rect(t.x, t.y, (t.w * v).max(t.h), t.h), r, accent);
            }
        }
        let k = r + 4.0;
        let x = t.x + k + (t.w - 2.0 * k) * v;
        g.circle(x, t.y + r, k + 2.5, BG);
        g.circle(x, t.y + r, k + 1.5 * grab, TEXT);
    }

    fn draw_controls(&mut self, g: &mut Gfx, accent: Rgba, dx: f32) {
        let tabs = rect(TABS.x + dx, TABS.y, TABS.w, TABS.h);
        g.fill(tabs, 12.0, Rgba(1.0, 1.0, 1.0, 0.05));
        let tw = (tabs.w - 6.0) / 3.0;
        g.fill(rect(tabs.x + 3.0 + tw * self.tab.v, tabs.y + 3.0, tw, tabs.h - 6.0), 9.0, Rgba(1.0, 1.0, 1.0, 0.11));
        for (i, name) in ["Ekran", "Renk", "Akış"].into_iter().enumerate() {
            let near = 1.0 - (self.tab.v - i as f32).abs().min(1.0);
            let near = if self.hover == Hit::Tab(i) { 1.0 } else { near };
            let c = Rgba(
                DIM.0 + (TEXT.0 - DIM.0) * near,
                DIM.1 + (TEXT.1 - DIM.1) * near,
                DIM.2 + (TEXT.2 - DIM.2) * near,
                1.0,
            );
            g.text(name, rect(tabs.x + 3.0 + tw * i as f32, tabs.y, tw, tabs.h), Font::Body, Align::Center, c);
        }

        let page = g.alpha;
        let mode = self.cfg.mode;
        let hues: Vec<_> = (0..=12).map(|i| (i as f32 / 12.0, Rgba::rgb(hsv(i as f32 / 12.0, 0.85, 1.0)))).collect();
        let tones = [(0.0, TEXT), (1.0, Rgba::rgb(hsv(self.cfg.hue, 1.0, 1.0)))];
        for i in 0..3 {
            let (name, value) = self.slot(i);
            let value = *value;
            let shown = match (mode, i) {
                (Mode::Screen, 2) => format!("%{:.0}", value * 200.0),
                (Mode::Color, 1) => format!("{:.0}°", value * 360.0),
                _ => format!("%{:.0}", value * 100.0),
            };
            let t = Ui::track(i);
            let t = rect(t.x + dx, t.y, t.w, t.h);
            // İlk satır (parlaklık) her kipte aynı, o yüzden sabit durur.
            g.alpha = if i == 0 { page } else { page * self.rows.v };
            g.text(name, rect(t.x, t.y - 27.0, 200.0, 20.0), Font::Body, Align::Left, TEXT);
            g.text(&shown, rect(t.x + t.w - 100.0, t.y - 27.0, 100.0, 20.0), Font::Body, Align::Right, DIM);
            let stops = match (mode, i) {
                (Mode::Color, 1) => Some(&hues[..]),
                (Mode::Color, 2) => Some(&tones[..]),
                _ => None,
            };
            self.slider(g, t, self.sliders[i].v, self.pressed(Hit::Slider(i)), accent, stops);
        }
        g.alpha = page;
    }

    fn draw_settings(&self, g: &Gfx, accent: Rgba, dx: f32) {
        let names = ["Port", "Renk sırası", "Ekran", "Beyaz sıcaklığı", "Film bantlarını atla", "Windows ile başlat"];
        for (row, name) in names.into_iter().enumerate() {
            let y = SET_Y + row as f32 * SET_H;
            g.text(name, rect(PAD + dx, y, 200.0, SET_H), Font::Body, Align::Left, TEXT);
            if row > 0 {
                g.fill(rect(PAD + dx, y, INNER, 1.0), 0.0, Rgba(1.0, 1.0, 1.0, 0.05));
            }
            let right = W - PAD + dx;
            match row {
                0..=2 => {
                    let value = match row {
                        0 => self.cfg.port.clone(),
                        1 => ORDERS[self.cfg.order].into(),
                        _ => format!("{} / {}", self.cfg.monitor.min(self.monitors - 1) + 1, self.monitors),
                    };
                    let (a, b) = Ui::step_rects(row);
                    for (r, d, glyph) in [(a, -1, "\u{E76B}"), (b, 1, "\u{E76C}")] {
                        self.icon_button(g, rect(r.x + dx, r.y, r.w, r.h), Hit::Step(row, d), glyph, false);
                    }
                    g.text(&value, rect(right - 112.0, y, 82.0, SET_H), Font::Body, Align::Center, TEXT);
                }
                3 => {
                    let t = rect(SMALL_TRACK.x + dx, y + SET_H / 2.0 - 2.0, SMALL_TRACK.w, SMALL_TRACK.h);
                    let stops = [(0.0, Rgba(1.0, 0.66, 0.34, 1.0)), (1.0, Rgba(0.93, 0.95, 1.0, 1.0))];
                    self.slider(g, t, self.temp.v, self.pressed(Hit::Temp), accent, Some(&stops));
                    let k = format!("{:.0}K", kelvin(self.cfg.temp));
                    g.text(&k, rect(right - 50.0, y, 50.0, SET_H), Font::Body, Align::Right, DIM);
                }
                _ => {
                    let v = self.toggles[row - 4].v;
                    let r = rect(right - 38.0, y + SET_H / 2.0 - 11.0, 38.0, 22.0);
                    g.fill(r, 11.0, Rgba(1.0, 1.0, 1.0, 0.12));
                    g.fill(r, 11.0, accent.a(v));
                    let k = 8.0 - self.pressed(Hit::Toggle(row - 4));
                    let ink = 0.95 - 0.87 * v;
                    g.circle(r.x + 11.0 + 16.0 * v, r.y + 11.0, k, Rgba(ink, ink, ink, 1.0));
                }
            }
        }
    }
}

/// LED'in önizlemedeki yeri: bölgesinin dayandığı kenar. Son değer: dikey mi.
fn place(z: &Zone) -> (f32, f32, bool) {
    let gaps = [z.x, 1.0 - z.x - z.w, z.y, 1.0 - z.y - z.h];
    let side = (0..4).min_by(|a, b| gaps[*a].total_cmp(&gaps[*b])).unwrap_or(0);
    let x = MON.x + MON.w * (z.x + z.w / 2.0).clamp(0.0, 1.0);
    let y = MON.y + MON.h * (z.y + z.h / 2.0).clamp(0.0, 1.0);
    const OUT: f32 = 7.0;
    match side {
        0 => (MON.x - OUT, y, true),
        1 => (MON.x + MON.w + OUT, y, true),
        2 => (x, MON.y - OUT, false),
        _ => (x, MON.y + MON.h + OUT, false),
    }
}
