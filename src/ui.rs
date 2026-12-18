//! Arayüz: tek pencere. Üstte canlı ekran önizlemesi, altta kip ve kaydırıcılar
//! ayarlar ya da LED yerleşimi. Her tıklama durumu anında değiştirir, görünüm yumuşakça izler.

use std::time::Instant;

use windows::Win32::Foundation::HWND;

use crate::config::{kelvin, Config, Mode, ORDERS};
use crate::engine::{hsv, shared, Link};
use crate::gfx::{rect, Align, Font, Gfx, Rect, Rgba};
use crate::layout::{snap, Edge, Layout, Slot, DENSITIES, MAX_COUNT, PITCH};

pub const W: f32 = 380.0;
pub const H: f32 = 520.0;
/// Pencerenin sürüklendiği üst şerit ve sağındaki düğmelerin başladığı yer.
pub const HEADER: f32 = 56.0;
pub const BUTTONS_X: f32 = W - 128.0;

const BG: Rgba = Rgba(0.075, 0.078, 0.090, 1.0);
const SCREEN: Rgba = Rgba(0.043, 0.047, 0.055, 1.0);
const TEXT: Rgba = Rgba(0.95, 0.95, 0.96, 1.0);
const DIM: Rgba = Rgba(0.60, 0.61, 0.65, 1.0);
const WARN: Rgba = Rgba(1.0, 0.72, 0.42, 1.0);
const LINE: Rgba = Rgba(1.0, 1.0, 1.0, 0.08);

const PAD: f32 = 24.0;
const INNER: f32 = W - 2.0 * PAD;
const PLACE: Rect = rect(W - 120.0, 14.0, 32.0, 32.0);
const GEAR: Rect = rect(W - 84.0, 14.0, 32.0, 32.0);
const CLOSE: Rect = rect(W - 48.0, 14.0, 32.0, 32.0);
const MON: Rect = rect(58.0, 92.0, 264.0, 148.0);
const TABS: Rect = rect(PAD, 280.0, INNER, 38.0);
const ROWS_Y: f32 = 336.0;
const ROW_H: f32 = 56.0;
const SET_Y: f32 = 274.0;
const SET_H: f32 = 38.0;
const PITCH_TRACK: Rect = rect(PAD, 387.0, INNER, 6.0);
const READY: Rect = rect(PAD, 426.0, INNER / 2.0 - 5.0, 38.0);
const FLIP: Rect = rect(PAD + INNER / 2.0 + 5.0, 426.0, INNER / 2.0 - 5.0, 38.0);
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
    Place,
    /// Yerleşim sayfasında monitör çevresindeki LED yuvası.
    Slot(usize),
    Count(i32),
    Inch(i32),
    Pitch,
    Ready,
    Flip,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Main,
    Settings,
    Layout,
}

/// Basılı tutarak yapılan çizim.
struct Stroke {
    from: (f32, f32),
    last: usize,
    erase: bool,
    moved: bool,
    /// Bu çizimde konan LED'ler; yenilerine yer açmak için geri alınmaz.
    keep: Vec<bool>,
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
    view: View,
    /// Geçişte arkada kalan sayfa.
    from: View,
    edit: Anim,
    /// Her yuvanın yanıklığı.
    marks: Vec<Anim>,
    stroke: Option<Stroke>,
    /// Aralık sürüklenirken başlangıçtaki yerleşim; ileri geri gitmek biçimi bozmaz.
    base: Option<Layout>,
    test: Vec<[f32; 3]>,
    pulse: f32,
    tick: f32,
    held: f32,
    pitch: Anim,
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
    pub fn new(hwnd: HWND, cfg: Config, size: (u32, u32, f32), autostart: bool, arrange: bool) -> Ui {
        let view = if arrange { View::Layout } else { View::Main };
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
            view,
            from: View::Main,
            edit: Anim::at(arrange as u8 as f32),
            marks: Vec::new(),
            stroke: None,
            base: None,
            test: Vec::new(),
            pulse: 0.0,
            tick: 0.0,
            held: 0.0,
            pitch: Anim::at(pitch_to_t(cfg.layout.pitch)),
            autostart,
            ports: Vec::new(),
            monitors: 1,
            page: Anim::at(1.0),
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

    /// Pencere gizlendi: şerit normal ışığına döner. Sayfa açık kalır, pencere
    /// yeniden görününce ilk kare renkleri geri koyar.
    pub fn hidden(&mut self) {
        self.test.clear();
        shared().test = None;
    }

    /// Sayfa değiştirir; geçiş sürüyorsa ekrandaki halinden devam eder.
    fn go(&mut self, to: View) {
        if to == self.view {
            return;
        }
        if self.page.v >= 0.5 || to == self.from {
            self.from = self.view;
            self.page.v = 1.0 - self.page.v;
        }
        self.view = to;
        self.page.to = 1.0;
        self.edit.to = (to == View::Layout) as u8 as f32;
        if to != View::Layout {
            self.hidden();
        }
    }

    /// Önizlemedeki monitör, gerçeğiyle aynı oranda.
    fn mon(&self) -> Rect {
        let (w, h) = self.cfg.layout.size;
        let k = (MON.w / w).min(MON.h / h);
        let (w, h) = (w * k, h * k);
        rect(MON.x + (MON.w - w) / 2.0, MON.y + (MON.h - h) / 2.0, w, h)
    }

    /// Noktaya en yakın yuva; ekranın ortalarındaysa hiçbiri.
    fn slot_at(&self, p: (f32, f32), reach: f32) -> Option<usize> {
        let m = self.mon();
        let (x, y) = ((p.0 - m.x) / m.w, (p.1 - m.y) / m.h);
        let (cx, cy) = (p.0.clamp(m.x, m.x + m.w), p.1.clamp(m.y, m.y + m.h));
        // Kenarın kendisine olan uzaklık: köşelerin dışında da doğru kenarı seçer.
        let sides = [
            (Edge::Top, (p.0 - cx).hypot(p.1 - m.y), x),
            (Edge::Right, (p.0 - m.x - m.w).hypot(p.1 - cy), y),
            (Edge::Bottom, (p.0 - cx).hypot(p.1 - m.y - m.h), x),
            (Edge::Left, (p.0 - m.x).hypot(p.1 - cy), y),
        ];
        let (edge, d, at) = sides.into_iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
        let inside = (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
        (d <= if inside { m.w.min(m.h) * 0.3 } else { reach })
            .then(|| self.cfg.layout.nearest(Slot { edge, at: at.clamp(0.0, 1.0) }))
    }

    fn set_layout(&mut self, l: Layout) {
        self.pitch.to = pitch_to_t(l.pitch);
        self.cfg.set_layout(l);
        self.apply();
    }

    fn add_leds(&mut self, d: i32) {
        let mut l = self.cfg.layout.clone();
        let most = l.total().min(MAX_COUNT).max(l.count);
        l.set_count((l.count as i32 + d).clamp(1, most as i32) as usize);
        self.set_layout(l);
    }

    /// Kaydırıcıdan gelen aralık; piyasadaki bir şeride yakınsa ona oturur.
    fn set_pitch(&mut self, mm: f32) {
        let base = self.base.as_ref().unwrap_or(&self.cfg.layout);
        let l = base.remake(snap(mm, 0.035), base.size);
        if l.pitch != self.cfg.layout.pitch {
            self.set_layout(l);
        }
    }

    fn draw_stroke(&mut self, p: (f32, f32)) {
        let Some(i) = self.slot_at(p, f32::MAX) else { return };
        let Some(s) = &mut self.stroke else { return };
        // LED'e tıklarken elin titremesi silme sayılmaz.
        if i == s.last || (!s.moved && (p.0 - s.from.0).hypot(p.1 - s.from.1) < 5.0) {
            return;
        }
        let mut l = self.cfg.layout.clone();
        let mut path = l.path(s.last, i);
        let (a, b) = (l.slot(s.last).edge as i32, l.slot(i).edge as i32);
        if (a - b).abs() == 2 {
            path = vec![i]; // karşı kenara atladı, aradakiler çizilmedi
        }
        if !s.moved {
            s.moved = true;
            path.insert(0, s.last);
        }
        for k in path {
            if s.erase {
                l.take(k);
            } else {
                s.keep[k] = true;
                l.put(k, &s.keep);
            }
        }
        s.last = i;
        self.hover = Hit::Slot(i);
        self.set_layout(l);
    }

    /// Yerleşim sayfası açıkken şeritte yanacak renkler: kenar başına bir renk,
    /// ilk LED beyaz ve zincir boyunca akan bir parlama.
    fn update_test(&mut self, dt: f32) {
        let l = &self.cfg.layout;
        let chain = l.chain();
        let n = chain.len() as f32;
        self.pulse = (self.pulse + dt * (n / 2.5).max(12.0)) % (n + 12.0);
        let test: Vec<_> = chain
            .iter()
            .enumerate()
            .map(|(k, i)| {
                if k == 0 || self.hover == Hit::Slot(*i) {
                    return [1.0; 3];
                }
                let back = self.pulse - k as f32;
                let hot = if back < 0.0 { (1.0 + back).max(0.0) } else { (1.0 - back / 8.0).max(0.0) };
                edge_color(l.slot(*i).edge).map(|v| v + (v + 0.35).min(1.0 - v) * hot)
            })
            .collect();
        self.test.clone_from(&test);
        shared().test = Some(test);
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
        if PLACE.has(p) {
            return Hit::Place;
        }
        if self.view == View::Layout {
            if let Some(i) = self.slot_at(p, 18.0) {
                return Hit::Slot(i);
            }
            for row in 0..2 {
                let (a, b) = Ui::step_rects(row);
                for (r, d) in [(a, -1), (b, 1)] {
                    if r.has(p) {
                        return if row == 0 { Hit::Count(d) } else { Hit::Inch(d) };
                    }
                }
            }
            return [(PITCH_TRACK.grow(12.0), Hit::Pitch), (READY, Hit::Ready), (FLIP, Hit::Flip)]
                .into_iter()
                .find(|(r, _)| r.has(p))
                .map_or(Hit::None, |(_, h)| h);
        }
        if self.mon().has(p) {
            return Hit::Power;
        }
        if self.view == View::Settings {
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
                self.go(if self.view == View::Settings { View::Main } else { View::Settings });
                if self.view == View::Settings {
                    self.ports = crate::serial::ports();
                    self.monitors = crate::capture::outputs().len().max(1);
                }
            }
            Hit::Place => self.go(if self.view == View::Layout { View::Main } else { View::Layout }),
            Hit::Slot(i) => {
                let l = &self.cfg.layout;
                let erase = l.lit[i];
                let mut keep = vec![false; l.total()];
                if !erase {
                    keep[i] = true;
                    let mut l = l.clone();
                    l.put(i, &keep);
                    self.set_layout(l);
                }
                self.stroke = Some(Stroke { from: p, last: i, erase, moved: !erase, keep });
            }
            Hit::Count(d) => {
                self.held = 0.0;
                self.add_leds(d);
            }
            Hit::Inch(d) => {
                let l = &self.cfg.layout;
                let now = l.size.0.hypot(l.size.1) / 25.4;
                let to = ((now * 2.0).round() + d as f32).clamp(20.0, 130.0) / 2.0;
                let l = l.remake(l.pitch, (l.size.0 * to / now, l.size.1 * to / now));
                self.set_layout(l);
            }
            Hit::Pitch => {
                self.base = Some(self.cfg.layout.clone());
                self.drag(p);
            }
            Hit::Ready => {
                let l = &self.cfg.layout;
                let mut new = Layout::new(l.count, l.pitch, l.size);
                if l.cw {
                    new.flip();
                }
                self.set_layout(new);
            }
            Hit::Flip => {
                let mut l = self.cfg.layout.clone();
                l.flip();
                self.pulse = 0.0;
                self.set_layout(l);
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
            Hit::Slider(_) | Hit::Temp => self.drag(p),
            Hit::Step(row, d) => {
                let cycle = |i: usize, n: usize| (i as i32 + d).rem_euclid(n as i32) as usize;
                match row {
                    0 if !self.ports.is_empty() => {
                        let i = self.ports.iter().position(|p| *p == self.cfg.port);
                        self.cfg.port = self.ports[i.map_or(0, |i| cycle(i, self.ports.len()))].clone();
                    }
                    1 => self.cfg.order = cycle(self.cfg.order, ORDERS.len()),
                    2 if self.monitors > 1 => {
                        self.cfg.monitor = cycle(self.cfg.monitor.min(self.monitors - 1), self.monitors);
                        let l = self.cfg.layout.remake(self.cfg.layout.pitch, crate::capture::size_mm(self.cfg.monitor));
                        self.set_layout(l);
                    }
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

    fn drag(&mut self, p: (f32, f32)) {
        let x = p.0;
        match self.press {
            Hit::Slot(_) => return self.draw_stroke(p),
            Hit::Pitch => return self.set_pitch(t_to_pitch((x - PITCH_TRACK.x) / PITCH_TRACK.w)),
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
            return self.drag(p);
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
        self.base = None;
        if let Some(s) = self.stroke.take() {
            // Sürüklemeden tıklanan LED zincirin başı olur.
            if !s.moved && p.0 >= 0.0 {
                let mut l = self.cfg.layout.clone();
                l.start = s.last;
                self.pulse = 0.0;
                self.set_layout(l);
            }
        }
        if pressed != Hit::None {
            self.cfg.save();
        }
        if pressed == Hit::Close && CLOSE.has(p) {
            return Action::Hide;
        }
        Action::None
    }

    pub fn wheel(&mut self, p: (f32, f32), notches: f32) {
        if self.press != Hit::None {
            return;
        }
        let row = |r: usize| rect(PAD, SET_Y + r as f32 * SET_H, INNER, SET_H);
        if self.view == View::Layout && row(0).has(p) {
            self.add_leds(notches.signum() as i32);
            self.cfg.save();
        } else if let Hit::Slider(i) = self.hit(p) {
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

        if self.view == View::Layout {
            if let Hit::Count(d) = self.press {
                // Basılı tutunca saymaya devam eder.
                self.held += dt;
                if self.held > 0.4 {
                    self.held -= 0.04;
                    self.add_leds(d);
                }
            }
            self.tick += dt;
            if self.dirty || self.tick > 0.015 {
                self.update_test(self.tick);
                self.tick = 0.0;
                self.dirty = true;
            }
        }
        let lit = &self.cfg.layout.lit;
        if self.marks.len() != lit.len() {
            self.marks = lit.iter().map(|b| Anim::at(*b as u8 as f32)).collect();
        }
        self.marks.iter_mut().zip(lit).for_each(|(m, b)| m.to = *b as u8 as f32);

        let mut moving = self.dirty;
        self.marks.iter_mut().for_each(|m| moving |= m.step(dt, 24.0));
        for (a, rate) in [
            (&mut self.page, 16.0),
            (&mut self.rows, 14.0),
            (&mut self.tab, 20.0),
            (&mut self.power, 12.0),
            (&mut self.push, 30.0),
            (&mut self.temp, 32.0),
            (&mut self.edit, 14.0),
            (&mut self.pitch, 32.0),
        ] {
            moving |= a.step(dt, rate);
        }
        self.sliders.iter_mut().for_each(|a| moving |= a.step(dt, 32.0));
        self.toggles.iter_mut().for_each(|a| moving |= a.step(dt, 20.0));
        // Vurgu rengi tek başına ancak gözle görülür kaydıysa yeni kare ister.
        self.accent.iter_mut().for_each(|a| moving |= a.step(dt, 6.0) && (a.to - a.v).abs() > 0.02);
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
        self.icon_button(g, GEAR, Hit::Gear, "\u{E713}", self.view == View::Settings);
        self.icon_button(g, PLACE, Hit::Place, "\u{E7F4}", self.view == View::Layout);
        self.icon_button(g, CLOSE, Hit::Close, "\u{E8BB}", false);

        // Sayfalar birbirinin içinden geçer.
        let p = self.page.v;
        let way = if self.view as u8 > self.from as u8 { 16.0 } else { -16.0 };
        let (page, dx) = if p < 0.5 { (self.from, -way * p) } else { (self.view, way * (1.0 - p)) };
        g.alpha = (2.0 * p - 1.0).abs();
        match page {
            View::Main => self.draw_controls(g, accent, dx),
            View::Settings => self.draw_settings(g, accent, dx),
            View::Layout => self.draw_layout(g, accent, dx),
        }
        g.alpha = 1.0;
        g.stroke(rect(0.0, 0.0, W, H), 18.0, LINE);
    }

    fn draw_monitor(&self, g: &Gfx) {
        let l = &self.cfg.layout;
        let mon = self.mon();
        let edit = self.edit.v;
        let chain = l.chain();
        let mut order = vec![None; l.total()];
        chain.iter().enumerate().for_each(|(k, i)| order[*i] = Some(k));
        // Yuvalar ekrandaki gerçek aralıklarıyla durur; işaretler de aralığa göre boylanır.
        let gap = l.pitch * mon.w / l.size.0;
        let long = (gap * 0.72).clamp(1.6, 7.0);
        for pass in 0..2 {
            for (i, at) in order.iter().enumerate() {
                let on = self.marks.get(i).map_or(0.0, |m| m.v);
                let s = l.slot(i);
                let c = match at {
                    Some(k) => {
                        let live = self.leds.get(*k).copied().unwrap_or_default();
                        let test = self.test.get(*k).copied().unwrap_or_default();
                        [0, 1, 2].map(|j| (live[j] + (test[j] - live[j]) * edit) * on)
                    }
                    None => edge_color(s.edge).map(|v| v * on * edit),
                };
                let (x, y) = spot(mon, s, 7.0);
                let peak = c.iter().cloned().fold(0.0, f32::max);
                if pass == 0 {
                    if peak > 0.004 {
                        let full = c.map(|v| v / peak);
                        g.glow(x, y, 46.0, Rgba::rgb(full).a(0.5 * peak * (gap / 8.3).min(1.0)));
                    }
                } else {
                    let near = if self.hover == Hit::Slot(i) { edit } else { 0.0 };
                    let (a, b) = (long + 1.5 * near, 3.0 + 3.0 * near);
                    let (w, h) = if matches!(s.edge, Edge::Left | Edge::Right) { (b, a) } else { (a, b) };
                    let r = rect(x - w / 2.0, y - h / 2.0, w, h);
                    let round = w.min(h) / 2.0;
                    let empty = 0.10 * on.max(edit) + 0.06 * edit + 0.4 * near;
                    g.fill(r, round, Rgba(1.0, 1.0, 1.0, empty));
                    g.fill(r, round, Rgba::rgb(c.map(|v| v + 0.25 * peak)).a(peak.sqrt()));
                    // Düzenlerken dolu yuva, parlamanın içinde de boş yuvadan açıkça ayrılsın.
                    if edit > 0.0 && peak > 0.004 {
                        g.fill(r, round, Rgba::rgb(c.map(|v| 0.5 + 0.5 * v / peak)).a(0.85 * on * edit));
                    }
                }
            }
        }
        g.fill(mon, 10.0, SCREEN);
        g.stroke(mon, 10.0, LINE);

        let (cx, cy) = (mon.x + mon.w / 2.0, mon.y + mon.h / 2.0);
        if edit > 0.0 {
            let (x, y) = spot(mon, l.slot(l.start), 20.0);
            g.text("1", rect(x - 10.0, y - 10.0, 20.0, 20.0), Font::Small, Align::Center, TEXT.a(edit));
            let placed = l.placed();
            let title = if placed == l.count {
                format!("{placed} LED yerleşti")
            } else {
                format!("{placed} / {} LED yerleşti", l.count)
            };
            let line = |dy: f32| rect(cx - MON.w / 2.0, cy + dy, MON.w, 20.0);
            let narrow = mon.w < 180.0; // dik duran ekran
            let title = if narrow { format!("{placed} / {}", l.count) } else { title };
            g.text(&title, line(if narrow { -10.0 } else { -32.0 }), Font::Title, Align::Center, TEXT.a(edit));
            if !narrow {
                g.text("Basılı tutup kenarda sürükle", line(-5.0), Font::Small, Align::Center, DIM.a(edit));
                g.text("Tıkladığın LED ilk LED olur", line(13.0), Font::Small, Align::Center, DIM.a(edit));
            }
        }
        if edit < 1.0 {
            let show = 1.0 - edit;
            let on = self.power.v;
            let cy = cy - 10.0;
            let r = 28.0 - 2.5 * self.pressed(Hit::Power);
            let hover = if self.hover == Hit::Power { 0.05 } else { 0.0 };
            g.circle(cx, cy, r, Rgba(1.0, 1.0, 1.0, (0.07 + hover + on * 0.86) * show));
            let ink = 0.62 - 0.55 * on;
            let face = rect(cx - 28.0, cy - 28.0, 56.0, 56.0);
            g.text("\u{E7E8}", face, Font::Power, Align::Center, Rgba(ink, ink, ink + 0.01, show));
            let label = if self.cfg.on { "Açık" } else { "Kapalı" };
            g.text(label, rect(mon.x, cy + 36.0, mon.w, 20.0), Font::Small, Align::Center, DIM.a(show));
        }
    }

    fn draw_layout(&self, g: &Gfx, accent: Rgba, dx: f32) {
        let l = &self.cfg.layout;
        let comma = |s: String| s.replace('.', ",");
        let inches = l.size.0.hypot(l.size.1) / 25.4;
        let rows = [("LED sayısı", l.count.to_string()), ("Monitör boyu", comma(format!("{inches:.1} inç")))];
        for (row, (name, value)) in rows.into_iter().enumerate() {
            let y = SET_Y + row as f32 * SET_H;
            g.text(name, rect(PAD + dx, y, 170.0, SET_H), Font::Body, Align::Left, TEXT);
            let (a, b) = Ui::step_rects(row);
            for (r, d, glyph) in [(a, -1, "\u{E738}"), (b, 1, "\u{E710}")] {
                let hit = if row == 0 { Hit::Count(d) } else { Hit::Inch(d) };
                self.icon_button(g, rect(r.x + dx, r.y, r.w, r.h), hit, glyph, false);
            }
            g.text(&value, rect(a.x + 30.0 + dx, y, b.x - a.x - 30.0, SET_H), Font::Body, Align::Center, TEXT);
        }

        let t = rect(PITCH_TRACK.x + dx, PITCH_TRACK.y, PITCH_TRACK.w, PITCH_TRACK.h);
        g.text("LED aralığı", rect(t.x, t.y - 27.0, 170.0, 20.0), Font::Body, Align::Left, TEXT);
        let mm = comma(format!("{:.1} mm, metrede {:.0}", l.pitch, 1000.0 / l.pitch));
        g.text(&mm, rect(t.x + t.w - 200.0, t.y - 27.0, 200.0, 20.0), Font::Body, Align::Right, DIM);
        self.slider(g, t, self.pitch.v, self.pressed(Hit::Pitch), accent, None);
        // Piyasadaki şeritlerin aralıkları; kaydırıcı bunlara oturur.
        for d in DENSITIES {
            let x = t.x + 7.0 + (t.w - 14.0) * pitch_to_t(1000.0 / d);
            g.fill(rect(x - 0.5, t.y + 13.0, 1.0, 4.0), 0.0, Rgba(1.0, 1.0, 1.0, 0.25));
        }

        for (r, hit, name) in [(READY, Hit::Ready, "Hazır dizilim"), (FLIP, Hit::Flip, "Yönü çevir")] {
            let r = rect(r.x + dx, r.y, r.w, r.h).grow(-1.5 * self.pressed(hit));
            g.fill(r, 12.0, Rgba(1.0, 1.0, 1.0, if self.hover == hit { 0.11 } else { 0.06 }));
            g.text(name, r, Font::Body, Align::Center, TEXT);
        }
        let side = |e| match e {
            Edge::Top => "üst",
            Edge::Right => "sağ",
            Edge::Bottom => "alt",
            Edge::Left => "sol",
        };
        let turn = if l.cw { "saat yönünde" } else { "saat yönünün tersine" };
        let note = format!("İlk LED {} kenarda, şerit {turn} ilerliyor", side(l.slot(l.start).edge));
        g.text(&note, rect(PAD + dx, 478.0, INNER, 20.0), Font::Small, Align::Center, DIM);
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

/// Yuvanın önizlemedeki yeri, ekran kenarından `out` kadar dışarıda.
fn spot(mon: Rect, s: Slot, out: f32) -> (f32, f32) {
    let (x, y) = s.xy();
    let (x, y) = (mon.x + mon.w * x, mon.y + mon.h * y);
    match s.edge {
        Edge::Top => (x, y - out),
        Edge::Right => (x + out, y),
        Edge::Bottom => (x, y + out),
        Edge::Left => (x - out, y),
    }
}

/// Yerleşim sayfasında kenarların renkleri; gerçek şeritte de aynısı yanar.
fn edge_color(e: Edge) -> [f32; 3] {
    let hue = match e {
        Edge::Top => 0.58,
        Edge::Right => 0.36,
        Edge::Bottom => 0.06,
        Edge::Left => 0.82,
    };
    hsv(hue, 0.9, 0.5)
}

fn pitch_to_t(mm: f32) -> f32 {
    (mm / PITCH.0).ln() / (PITCH.1 / PITCH.0).ln()
}

fn t_to_pitch(t: f32) -> f32 {
    PITCH.0 * (PITCH.1 / PITCH.0).powf(t.clamp(0.0, 1.0))
}