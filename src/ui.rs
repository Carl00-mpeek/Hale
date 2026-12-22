//! Arayüz: tek pencere. Üstte canlı ekran önizlemesi, altta kip ve kaydırıcılar
//! ayarlar ya da LED yerleşimi. Her tıklama durumu anında değiştirir, görünüm yumuşakça izler.

use std::time::Instant;

use windows::Win32::Foundation::HWND;

use crate::capture::{pick, place_name, screens, size_mm, Screen};
use crate::config::{kelvin, Config, Mode, ORDERS};
use crate::engine::{hsv, shared, Link};
use crate::gfx::{rect, Align, Font, Gfx, Rect, Rgba};
use crate::layout::{snap, Edge, Layout, Slot, DENSITIES, MAX_COUNT, PITCH};
use crate::update::{Update, VERSION};

pub const W: f32 = 380.0;
pub const H: f32 = 544.0;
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
/// Yerleşim sayfası: üstte hazır/elle seçimi, altında satırlar.
const WAYS: Rect = rect(PAD, 264.0, INNER, 32.0);
const LAY_Y: f32 = 299.0;
const LAY_H: f32 = 27.0;
const PITCH_TRACK: Rect = rect(PAD, 459.0, INNER, 6.0);
const ACTS_Y: f32 = 479.0;
const ACTS_H: f32 = 30.0;
const FOLLOW: Rect = rect(PAD, 511.0, INNER, 28.0);
/// Yeni sürüm haberi: ana sayfada düğme, ayarlarda son satır.
const NEWS: Rect = rect(PAD, 503.0, INNER, 30.0);
const VERSION_Y: f32 = SET_Y + 6.0 * SET_H;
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
    /// Şeridin dolaştığı dikdörtgenin eni (0) ya da boyu (1).
    Strip(usize, i32),
    /// Yanların (0) ya da üstle altın (1) okuma derinliği.
    Reach(usize, i32),
    /// Prismatik'teki dizilimi alır, hemen ardından basılırsa geri verir.
    Prism,
    Pitch,
    Ready,
    Flip,
    /// Hazır dizilim (0) ya da elle dizme (1).
    Way(usize),
    /// Elle dizmede şeridin LED'i.
    Led(usize),
    Gap(i32),
    Follow,
    /// Elle dizerken boş yer: seçimi bırakır.
    Away,
    /// Yeni sürümün sayfasını açar ya da yeniden denetler.
    Update,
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

/// Elle dizmede tutulan LED.
struct Grab {
    base: Layout,
    from: (f32, f32),
    /// İmlecin LED'e göre yeri.
    off: (f32, f32),
    moved: bool,
}

pub enum Action {
    None,
    Hide,
    Autostart(bool),
    Update,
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
    update: Update,
    seq: u64,
    last: Instant,
    dirty: bool,
    hover: Hit,
    press: Hit,
    view: View,
    /// Geçişte arkada kalan sayfa.
    from: View,
    edit: Anim,
    /// Önizlemedeki okuma derinliği ve üzerine gelinenin vurgusu.
    reach: [Anim; 2],
    shade: [Anim; 2],
    /// Her yuvanın yanıklığı.
    marks: Vec<Anim>,
    stroke: Option<Stroke>,
    /// Elle dizme: seçili LED, seçimin şeritte tek başına parlaması, sonrakilerin kayması.
    sel: usize,
    solo: bool,
    follow: bool,
    follow_on: Anim,
    hand: Anim,
    /// LED işaretlerinin önizlemedeki yeri.
    dots: Vec<[Anim; 2]>,
    grab: Option<Grab>,
    /// Ekran boyu adımlanırken ilk ve son dizilim. Hep ilkinden hesaplanır ki
    /// boyu büyütüp geri almak LED'leri yerinden oynatmasın.
    resized: Option<(Layout, Layout)>,
    /// Prismatik'te kayıtlı dizilim ve monitörü.
    prism: Option<(usize, Layout)>,
    /// Alınmadan önceki monitör ve dizilim, alınan dizilim.
    undo: Option<((usize, String), Layout, Layout)>,
    /// Aralık sürüklenirken başlangıçtaki yerleşim; ileri geri gitmek biçimi bozmaz.
    base: Option<Layout>,
    test: Vec<[f32; 3]>,
    pulse: f32,
    tick: f32,
    held: f32,
    pitch: Anim,
    autostart: bool,
    ports: Vec<String>,
    screens: Vec<Screen>,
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
            update: Update::Checking,
            seq: u64::MAX,
            last: Instant::now(),
            dirty: true,
            hover: Hit::None,
            press: Hit::None,
            view,
            from: View::Main,
            edit: Anim::at(arrange as u8 as f32),
            reach: [Anim::at(cfg.layout.reach.0), Anim::at(cfg.layout.reach.1)],
            shade: [Anim::at(0.0), Anim::at(0.0)],
            marks: Vec::new(),
            stroke: None,
            sel: 0,
            solo: false,
            follow: true,
            follow_on: Anim::at(1.0),
            hand: Anim::at(cfg.layout.manual as u8 as f32),
            dots: Vec::new(),
            grab: None,
            base: None,
            resized: None,
            prism: if arrange { prismatik() } else { None },
            undo: None,
            test: Vec::new(),
            pulse: 0.0,
            tick: 0.0,
            held: 0.0,
            pitch: Anim::at(pitch_to_t(cfg.layout.pitch)),
            autostart,
            ports: Vec::new(),
            screens: Vec::new(),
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
        self.solo = false;
        if to == View::Layout {
            self.prism = prismatik();
        } else {
            self.hidden();
        }
    }

    /// Önizlemedeki monitör, gerçeğiyle aynı oranda.
    fn mon(&self) -> Rect {
        let (w, h) = self.cfg.layout.screen;
        let k = (MON.w / w).min(MON.h / h);
        let (w, h) = (w * k, h * k);
        rect(MON.x + (MON.w - w) / 2.0, MON.y + (MON.h - h) / 2.0, w, h)
    }

    /// Noktaya en yakın yuva; ekranın ortalarındaysa hiçbiri.
    fn slot_at(&self, p: (f32, f32), reach: f32) -> Option<usize> {
        let m = self.mon();
        let (s, d, inside) = self.project(p);
        (d <= if inside { m.w.min(m.h) * 0.3 } else { reach }).then(|| self.cfg.layout.nearest(s))
    }

    /// Noktaya en yakın kenar yeri, uzaklığı ve noktanın ekranın içinde olup olmadığı.
    fn project(&self, p: (f32, f32)) -> (Slot, f32, bool) {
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
        let near = sides.into_iter().reduce(|a, b| if b.1 < a.1 { b } else { a });
        let (edge, d, at) = near.unwrap_or((Edge::Bottom, 0.0, 0.5));
        let inside = (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
        (Slot { edge, at: at.clamp(0.0, 1.0) }, d, inside)
    }

    /// Önizlemede bir milimetre: yatayda ve dikeyde.
    fn scale(&self, flat: bool) -> f32 {
        let (m, s) = (self.mon(), self.cfg.layout.size);
        if flat { m.w / s.0 } else { m.h / s.1 }
    }

    /// Elle dizilen LED'in önizlemedeki yeri. Kenardakiler ekranın hemen dışında durur.
    fn led_px(&self, i: usize) -> (f32, f32) {
        let l = &self.cfg.layout;
        let (s, depth) = (l.place(i), l.hand[i].depth);
        spot(self.mon(), s, if depth > 0.0 { -depth * self.scale(!s.edge.flat()) } else { 7.0 })
    }

    fn led_at(&self, p: (f32, f32)) -> Option<usize> {
        let far = |i: &usize| {
            let (x, y) = self.led_px(*i);
            (p.0 - x).hypot(p.1 - y)
        };
        let near = (0..self.cfg.layout.hand.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        near.filter(|i| far(i) < 13.0)
    }

    fn set_manual(&mut self, on: bool) {
        let mut l = self.cfg.layout.clone();
        if l.manual == on {
            return;
        }
        l.set_manual(on);
        if on && self.hand.v < 0.05 {
            self.lift(&l);
        }
        self.hand.to = on as u8 as f32;
        self.solo = false;
        self.set_layout(l);
    }

    fn select(&mut self, i: usize) {
        self.sel = i;
        self.solo = true;
        self.dirty = true;
    }

    fn nudge(&mut self, d: i32) {
        let mut l = self.cfg.layout.clone();
        l.nudge(self.sel, d as f32, self.follow);
        self.solo = true;
        self.set_layout(l);
    }

    fn move_led(&mut self, p: (f32, f32)) {
        let q = self.grab.as_ref().map_or(p, |g| (p.0 - g.off.0, p.1 - g.off.1));
        let (s, d, inside) = self.project(q);
        let (k, deep) = (self.scale(s.edge.flat()), self.scale(!s.edge.flat()));
        let Some(g) = &mut self.grab else { return };
        // Tıklarken elin titremesi LED'i oynatmaz.
        if !g.moved && (p.0 - g.from.0).hypot(p.1 - g.from.1) < 3.0 {
            return;
        }
        g.moved = true;
        let mut l = g.base.clone();

        let to = l.led(s, if inside { d / deep } else { 0.0 });
        l.move_led(self.sel, to, self.follow, (3.0 / k).min(l.pitch * 0.35));
        self.set_layout(l);
    }


    fn set_layout(&mut self, l: Layout) {
        self.sel = self.sel.min(l.count - 1);
        self.pitch.to = pitch_to_t(l.pitch);
        self.cfg.set_layout(l);
        self.apply();
    }

    fn add_leds(&mut self, d: i32) {
        let mut l = self.cfg.layout.clone();
        let most = if l.manual { MAX_COUNT } else { l.total().min(MAX_COUNT).max(l.count) };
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

    /// Ekran boyunu onda bir inç adımlarla değiştirir; en boy oranı ve şeridin payı korunur.
    fn add_inches(&mut self, d: i32) {
        let l = &self.cfg.layout;
        let to = ((inches(l.screen) * 10.0).round() + d as f32).clamp(100.0, 650.0) / 10.0;
        let k = to / inches(l.screen);
        self.measure((l.screen.0 * k, l.screen.1 * k), (l.size.0 * k, l.size.1 * k));
    }

    /// Şeridin dolaştığı dikdörtgenin bir kenarını birer milimetre değiştirir.
    fn add_strip(&mut self, axis: usize, d: i32) {
        let (screen, mut size) = (self.cfg.layout.screen, self.cfg.layout.size);
        let (side, len) = if axis == 0 { (&mut size.0, screen.0) } else { (&mut size.1, screen.1) };
        *side = (side.round() + d as f32).clamp((len * 0.5).ceil(), (len * 1.4).floor());
        self.measure(screen, size);
    }

    /// Okuma derinliğini yüzde birer değiştirir; dizilim aynı kalır.
    fn add_reach(&mut self, axis: usize, d: i32) {
        let mut l = self.cfg.layout.clone();
        let mut r = l.reach;
        let side = if axis == 0 { &mut r.0 } else { &mut r.1 };
        *side = ((*side * 100.0).round() + d as f32) / 100.0;
        l.set_reach(r);
        self.set_layout(l);
    }

    fn measure(&mut self, screen: (f32, f32), size: (f32, f32)) {
        let now = self.cfg.layout.clone();
        let from = match self.resized.take() {
            Some((from, last)) if last == now => from,
            _ => now,
        };
        let same = |a: f32, b: f32| (a / b - 1.0).abs() < 0.001;
        let mut l = if same(size.0, from.size.0) && same(size.1, from.size.1) {
            from.clone()
        } else {
            from.remake(from.pitch, size)
        };
        if !same(screen.0, from.screen.0) {
            l.screen = screen;
        }
        self.resized = Some((from, l.clone()));
        self.set_layout(l);
    }

    /// Işığın geldiği ekranın `screens` içindeki yeri.
    fn screen(&self) -> usize {
        pick(self.screens.iter().map(|s| s.id.as_str()), &self.cfg.monitor_id, self.cfg.monitor)
    }

    /// Alınan Prismatik dizilimi hâlâ ekranda mı; öyleyse düğme geri alır.
    fn taken(&self) -> bool {
        self.undo.as_ref().is_some_and(|(_, _, new)| *new == self.cfg.layout)
    }

    fn take_prismatik(&mut self) {
        let undo = self.undo.take();
        let (monitor, l) = match undo {
            Some((monitor, old, new)) if new == self.cfg.layout => (monitor, old),
            _ => {
                let Some((monitor, l)) = self.prism.clone() else { return };
                let old = (self.cfg.monitor, self.cfg.monitor_id.clone());
                self.undo = Some((old, self.cfg.layout.clone(), l.clone()));
                let id = screens().into_iter().nth(monitor).map_or(String::new(), |s| s.id);
                ((monitor, id), l)
            }
        };
        (self.cfg.monitor, self.cfg.monitor_id) = monitor;
        if l.manual && self.hand.v < 0.05 {
            self.lift(&self.cfg.layout.clone());
        }
        self.hand.to = l.manual as u8 as f32;
        self.solo = false;
        self.pulse = 0.0;
        self.set_layout(l);
    }

    /// Elle dizme işaretleri `l`in hazır dizilimdeki yerlerinden kalkıp yerlerine kayar.
    fn lift(&mut self, l: &Layout) {
        let mon = self.mon();
        let from = l.chain().into_iter().map(|i| spot(mon, l.slot(i), 7.0));
        self.dots = from.map(|(x, y)| [Anim::at(x), Anim::at(y)]).collect();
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
        // Şerit sırasıyla her LED'in kenarı ve beyaz yanıp yanmadığı.
        let leds: Vec<(Edge, bool)> = if l.manual {
            let white = |i| if self.solo { i == self.sel } else { i == 0 || self.hover == Hit::Led(i) };
            (0..l.hand.len()).map(|i| (l.place(i).edge, white(i))).collect()
        } else {
            let chain = l.chain().into_iter().enumerate();
            chain.map(|(k, i)| (l.slot(i).edge, k == 0 || self.hover == Hit::Slot(i))).collect()
        };
        let n = leds.len() as f32;
        self.pulse = (self.pulse + dt * (n / 2.5).max(12.0)) % (n + 12.0);
        let solo = l.manual && self.solo;
        let test: Vec<_> = leds
            .iter()
            .enumerate()
            .map(|(k, (edge, white))| {
                if *white {
                    return [1.0; 3];
                }
                // Seçili LED şeritte bir bakışta bulunsun: diğerleri kısılır, akış durur.
                if solo {
                    return edge_color(*edge).map(|v| v * 0.12);
                }
                let back = self.pulse - k as f32;
                let hot = if back < 0.0 { (1.0 + back).max(0.0) } else { (1.0 - back / 8.0).max(0.0) };
                edge_color(*edge).map(|v| v + (v + 0.35).min(1.0 - v) * hot)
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

    /// Yerleşim satırındaki − ve + düğmeleri, aralarında değer durur.
    #[allow(clippy::type_complexity)]
    fn lay_steps(row: usize) -> Vec<(Rect, Rect, fn(i32) -> Hit)> {
        let y = LAY_Y + row as f32 * LAY_H + 0.5;
        let pair = |left: f32, right: f32| (rect(left, y, 26.0, 26.0), rect(right - 26.0, y, 26.0, 26.0));
        let end = W - PAD;
        let (a, b) = pair(end - 142.0, end);
        match row {
            0 => vec![(a, b, Hit::Count)],
            1 => vec![(a, b, Hit::Inch)],
            2 | 3 => {
                let ((a, b), (c, d)) = (pair(end - 206.0, end - 110.0), pair(end - 96.0, end));
                if row == 2 {
                    vec![(a, b, |d| Hit::Strip(0, d)), (c, d, |d| Hit::Strip(1, d))]
                } else {
                    vec![(a, b, |d| Hit::Reach(0, d)), (c, d, |d| Hit::Reach(1, d))]
                }
            }
            _ => vec![(a, b, Hit::Gap)],
        }
    }

    /// Alttaki düğmeler; Prismatik'te dizilim yoksa iki tanedir.
    fn acts(&self) -> Vec<(Rect, Hit)> {
        let widths: &[f32] = if self.prism.is_some() { &[96.0, 96.0, 124.0] } else { &[162.0, 162.0] };
        let mut x = PAD;
        let hits = [Hit::Ready, Hit::Flip, Hit::Prism];
        let place = widths.iter().zip(hits).map(|(w, hit)| {
            let r = rect(x, ACTS_Y, *w, ACTS_H);
            x += w + 8.0;
            (r, hit)
        });
        place.collect()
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
            let manual = self.cfg.layout.manual;
            if WAYS.has(p) {
                return Hit::Way((p.0 > W / 2.0) as usize);
            }
            if manual {
                if let Some(i) = self.led_at(p) {
                    return Hit::Led(i);
                }
                if self.mon().grow(18.0).has(p) {
                    return Hit::Away;
                }
            } else if let Some(i) = self.slot_at(p, 18.0) {
                return Hit::Slot(i);
            }
            for (a, b, hit) in (0..4 + manual as usize).flat_map(Ui::lay_steps) {
                for (r, d) in [(a, -1), (b, 1)] {
                    if r.has(p) {
                        return hit(d);
                    }
                }
            }
            if manual && FOLLOW.has(p) {
                return Hit::Follow;
            }
            return std::iter::once((PITCH_TRACK.grow(11.0), Hit::Pitch))
                .chain(self.acts())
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
                None if rect(W / 2.0, VERSION_Y, W / 2.0 - PAD, SET_H).has(p) => Hit::Update,
                None => Hit::None,
            };
        }
        if NEWS.has(p) && matches!(self.update, Update::New(_)) {
            return Hit::Update;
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

    /// Bulunan yeni sürüm, kullanıcıya daha önce bildirilmediyse.
    pub fn news(&mut self) -> Option<String> {
        let Update::New(v) = shared().update.clone() else { return None };
        if self.cfg.told == v {
            return None;
        }
        self.cfg.told.clone_from(&v);
        self.apply();
        self.cfg.save();
        Some(v)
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
                    self.screens = screens();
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
            Hit::Way(i) => self.set_manual(i == 1),
            Hit::Led(i) => {
                let (x, y) = self.led_px(i);
                self.grab = Some(Grab {
                    base: self.cfg.layout.clone(),
                    from: p,
                    off: (p.0 - x, p.1 - y),
                    moved: false,
                });
                self.select(i);
            }
            Hit::Gap(d) => {
                self.held = 0.0;
                self.nudge(d);
            }
            Hit::Follow => {
                self.follow = !self.follow;
                self.follow_on.to = self.follow as u8 as f32;
            }
            Hit::Away => self.solo = false,
            Hit::Count(d) => {
                self.held = 0.0;
                self.add_leds(d);
            }
            Hit::Inch(d) => {
                self.held = 0.0;
                self.add_inches(d);
            }
            Hit::Strip(axis, d) => {
                self.held = 0.0;
                self.add_strip(axis, d);
            }
            Hit::Reach(axis, d) => {
                self.held = 0.0;
                self.add_reach(axis, d);
            }
            Hit::Prism => self.take_prismatik(),
            Hit::Pitch => {
                self.base = Some(self.cfg.layout.clone());
                self.drag(p);
            }
            Hit::Ready if self.cfg.layout.manual => {
                let mut l = self.cfg.layout.clone();
                l.even();
                self.solo = false;
                self.set_layout(l);
            }
            Hit::Ready => {
                let l = &self.cfg.layout;
                let mut new = Layout::new(l.count, l.pitch, l.size);
                if l.cw {
                    new.flip();
                }
                new.hand.clone_from(&l.hand);
                (new.screen, new.reach) = (l.screen, l.reach);
                self.set_layout(new);
            }
            Hit::Flip => {
                let mut l = self.cfg.layout.clone();
                l.flip();
                self.pulse = 0.0;
                // Seçili LED yerinde kalır, numarası değişir; işaretler de.
                self.sel = l.count - 1 - self.sel.min(l.count - 1);
                self.dots.reverse();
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
                    2 if self.screens.len() > 1 => {
                        let i = cycle(self.screen(), self.screens.len());
                        (self.cfg.monitor, self.cfg.monitor_id) = (i, self.screens[i].id.clone());
                        let (l, screen) = (&self.cfg.layout, size_mm(i));
                        // Şeridin ekrana göre payı aynı kalır.
                        let size = (l.size.0 * screen.0 / l.screen.0, l.size.1 * screen.1 / l.screen.1);
                        let mut l = l.remake(l.pitch, size);
                        l.screen = screen;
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
            Hit::Close | Hit::Update | Hit::None => {}
        }
        Action::None
    }

    fn drag(&mut self, p: (f32, f32)) {
        let x = p.0;
        match self.press {
            Hit::Slot(_) => return self.draw_stroke(p),
            Hit::Led(_) => return self.move_led(p),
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
        self.grab = None;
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
        if pressed == Hit::Update && self.hit(p) == Hit::Update {
            return Action::Update;
        }
        Action::None
    }

    pub fn wheel(&mut self, p: (f32, f32), notches: f32) {
        if self.press != Hit::None {
            return;
        }
        let row = |r: usize| rect(PAD, LAY_Y + r as f32 * LAY_H, INNER, LAY_H);
        let d = notches.signum() as i32;
        let manual = self.view == View::Layout && self.cfg.layout.manual;
        if self.view == View::Layout && row(0).has(p) {
            self.add_leds(d);
            self.cfg.save();
        } else if self.view == View::Layout && row(1).has(p) {
            self.add_inches(d);
            self.cfg.save();
        } else if self.view == View::Layout && row(2).has(p) && p.0 > W - PAD - 206.0 {
            self.add_strip((p.0 > W - PAD - 103.0) as usize, d);
            self.cfg.save();
        } else if self.view == View::Layout && row(3).has(p) && p.0 > W - PAD - 206.0 {
            self.add_reach((p.0 > W - PAD - 103.0) as usize, d);
            self.cfg.save();
        } else if manual && row(4).has(p) {
            self.nudge(d);
            self.cfg.save();
        } else if manual && self.mon().grow(18.0).has(p) {
            // Monitörün üzerinde tekerlek şeritte LED LED gezer.
            let n = self.cfg.layout.count as i32;
            self.select((self.sel as i32 - d).rem_euclid(n) as usize);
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
                self.update.clone_from(&s.update);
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
            if let Hit::Count(d) | Hit::Inch(d) | Hit::Strip(_, d) | Hit::Reach(_, d) | Hit::Gap(d) = self.press {
                // Basılı tutunca saymaya devam eder.
                self.held += dt;
                if self.held > 0.4 {
                    self.held -= 0.04;
                    match self.press {
                        Hit::Count(_) => self.add_leds(d),
                        Hit::Inch(_) => self.add_inches(d),
                        Hit::Strip(axis, _) => self.add_strip(axis, d),
                        Hit::Reach(axis, _) => self.add_reach(axis, d),
                        _ => self.nudge(d),
                    }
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

        if self.cfg.layout.manual {
            let n = self.cfg.layout.hand.len();
            self.dots.truncate(n);
            for i in 0..n {
                let (x, y) = self.led_px(i);
                match self.dots.get_mut(i) {
                    Some(d) => (d[0].to, d[1].to) = (x, y),
                    None => self.dots.push([Anim::at(x), Anim::at(y)]),
                }
            }
        }

        let reach = self.cfg.layout.reach;
        for (axis, to) in [reach.0, reach.1].into_iter().enumerate() {
            self.reach[axis].to = to;
            let on = |h: Hit| matches!(h, Hit::Reach(a, _) if a == axis);
            self.shade[axis].to = (on(self.hover) || on(self.press)) as u8 as f32;
        }

        let mut moving = self.dirty;
        self.reach.iter_mut().for_each(|a| moving |= a.step(dt, 32.0));
        self.shade.iter_mut().for_each(|a| moving |= a.step(dt, 20.0));
        self.dots.iter_mut().flatten().for_each(|a| moving |= a.step(dt, 48.0));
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
            (&mut self.hand, 18.0),
            (&mut self.follow_on, 20.0),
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
        let hand = self.hand.v;
        let gap = l.pitch * self.scale(true);
        let long = |tall: bool| (l.pitch * self.scale(!tall) * 0.72).clamp(1.6, 7.0);
        let mix = |k: usize, on: f32| {
            let live = self.leds.get(k).copied().unwrap_or_default();
            let test = self.test.get(k).copied().unwrap_or_default();
            [0, 1, 2].map(|j| (live[j] + (test[j] - live[j]) * edit) * on)
        };
        let mut bars = Vec::new();
        if hand < 1.0 {
            // Yuvalar ekrandaki gerçek aralıklarıyla durur; işaretler de aralığa göre boylanır.
            let mut order = vec![None; l.total()];
            l.chain().iter().enumerate().for_each(|(k, i)| order[*i] = Some(k));
            for (i, at) in order.iter().enumerate() {
                let on = self.marks.get(i).map_or(0.0, |m| m.v);
                let s = l.slot(i);
                let (x, y) = spot(mon, s, 7.0);
                bars.push(Bar {
                    x,
                    y,
                    tall: matches!(s.edge, Edge::Left | Edge::Right),
                    color: at.map_or_else(|| edge_color(s.edge).map(|v| v * on * edit), |k| mix(k, on)),
                    on,
                    near: if self.hover == Hit::Slot(i) { edit } else { 0.0 },
                    show: 1.0 - hand,
                    inside: false,
                });
            }
        }
        if hand > 0.0 {
            for (i, (d, led)) in self.dots.iter().zip(&l.hand).enumerate() {
                let picked = self.solo && i == self.sel;
                bars.push(Bar {
                    x: d[0].v,
                    y: d[1].v,
                    tall: matches!(l.place(i).edge, Edge::Left | Edge::Right),
                    color: mix(i, 1.0),
                    on: 1.0,
                    near: if picked || self.hover == Hit::Led(i) { edit } else { 0.0 },
                    show: hand,
                    inside: led.depth > 0.0,
                });
            }
        }
        let glow = |b: &Bar| {
            let peak = b.color.iter().cloned().fold(0.0, f32::max);
            if peak > 0.004 {
                let full = b.color.map(|v| v / peak);
                g.glow(b.x, b.y, 46.0, Rgba::rgb(full).a(0.5 * peak * (gap / 8.3).min(1.0) * b.show));
            }
        };
        let mark = |b: &Bar| {
            let peak = b.color.iter().cloned().fold(0.0, f32::max);
            let (p, q) = (long(b.tall) + 1.5 * b.near, 3.0 + 3.0 * b.near);
            let (w, h) = if b.tall { (q, p) } else { (p, q) };
            let r = rect(b.x - w / 2.0, b.y - h / 2.0, w, h);
            let round = w.min(h) / 2.0;
            let empty = 0.10 * b.on.max(edit) + 0.06 * edit + 0.4 * b.near;
            g.fill(r, round, Rgba(1.0, 1.0, 1.0, empty * b.show));
            g.fill(r, round, Rgba::rgb(b.color.map(|v| v + 0.25 * peak)).a(peak.sqrt() * b.show));
            // Düzenlerken dolu yuva, parlamanın içinde de boş yuvadan açıkça ayrılsın.
            if edit > 0.0 && peak > 0.004 {
                g.fill(r, round, Rgba::rgb(b.color.map(|v| 0.5 + 0.5 * v / peak)).a(0.85 * b.on * edit * b.show));
            }
        };
        bars.iter().filter(|b| !b.inside).for_each(glow);
        bars.iter().filter(|b| !b.inside).for_each(mark);
        g.fill(mon, 10.0, SCREEN);
        if edit > 0.0 {
            // LED'lerin okuduğu alan; ayarı üzerine gelinen kenarlar belirginleşir.
            let (w, h) = (mon.w * self.reach[0].v, mon.h * self.reach[1].v);
            let sides = [rect(mon.x, mon.y, w, mon.h), rect(mon.x + mon.w - w, mon.y, w, mon.h)];
            let flats = [rect(mon.x, mon.y, mon.w, h), rect(mon.x, mon.y + mon.h - h, mon.w, h)];
            for (pair, shade) in [(sides, &self.shade[0]), (flats, &self.shade[1])] {
                let ink = Rgba(1.0, 1.0, 1.0, (0.03 + 0.11 * shade.v) * edit);
                // Ortada birleşince tek parça çizilir, arada köşe izi kalmasın.
                if pair[0].w * pair[0].h > 0.497 * mon.w * mon.h {
                    g.fill(mon, 10.0, ink);
                    continue;
                }
                pair.into_iter().for_each(|r| g.fill(r, 10.0f32.min(r.w.min(r.h) / 2.0), ink));
            }
        }
        g.stroke(mon, 10.0, LINE);

        let (cx, cy) = (mon.x + mon.w / 2.0, mon.y + mon.h / 2.0);
        if edit > 0.0 {
            let number = |n: usize, (x, y): (f32, f32), c: Rgba| {
                g.text(&n.to_string(), rect(x - 14.0, y - 10.0, 28.0, 20.0), Font::Small, Align::Center, c)
            };
            let line = |dy: f32| rect(cx - MON.w / 2.0, cy + dy, MON.w, 20.0);
            let narrow = mon.w < 180.0; // dik duran ekran
            let (title, one, two);
            if hand < 0.5 {
                number(1, spot(mon, l.slot(l.start), 20.0), TEXT.a(edit));
                let placed = l.placed();
                title = match (narrow, placed == l.count) {
                    (true, _) => format!("{placed} / {}", l.count),
                    (_, true) => format!("{placed} LED yerleşti"),
                    _ => format!("{placed} / {} LED yerleşti", l.count),
                };
                one = "Basılı tutup kenarda sürükle".into();
                two = "Tıkladığın LED ilk LED olur";
            } else {
                let tag = |i: usize, c: Rgba| {
                    let (Some(d), Some(led)) = (self.dots.get(i), l.hand.get(i)) else { return };
                    let out = if led.depth > 0.0 { 14.0 } else { 13.0 };
                    let (dx, dy) = match l.place(i).edge {
                        Edge::Top => (0.0, -out),
                        Edge::Right => (out, 0.0),
                        Edge::Bottom => (0.0, out),
                        Edge::Left => (-out, 0.0),
                    };
                    number(i + 1, (d[0].v + dx, d[1].v + dy), c);
                };
                let apart = (self.dots.first().zip(self.dots.get(self.sel)))
                    .is_some_and(|(a, b)| (a[0].v - b[0].v).hypot(a[1].v - b[1].v) > 20.0);
                if self.solo {
                    tag(self.sel, TEXT.a(edit));
                }
                if !self.solo || apart {
                    tag(0, if self.solo { DIM } else { TEXT }.a(edit));
                }
                if self.solo {
                    title = format!("{}. LED", self.sel + 1);
                    one = match self.sel {
                        0 => "Şeridin başı".into(),
                        i => format!("Önceki LED'e {}", cm(l.distance(i))),
                    };
                    two = "Şeritte beyaz yanan bu";
                } else {
                    title = format!("{} LED", l.count);
                    one = "Tıkladığın LED şeritte yanar".into();
                    two = "Tutup istediğin yere sürükle";
                }
            }
            // Ekranın ortasına konan LED yazının altında kalmasın: yaklaştıkça yazı solar.
            let clear = (self.dots.iter().zip(&l.hand)).filter(|(_, led)| led.depth > 0.0).fold(1.0, |m: f32, (d, _)| {
                let far = ((d[0].v - cx).abs() - 88.0).max((d[1].v - cy).abs() - 38.0);
                m.min((far / 12.0).clamp(0.12, 1.0))
            });
            let ink = edit * (2.0 * hand - 1.0).abs() * (1.0 - hand * (1.0 - clear));
            g.text(&title, line(if narrow { -10.0 } else { -32.0 }), Font::Title, Align::Center, TEXT.a(ink));
            if !narrow {
                g.text(&one, line(-5.0), Font::Small, Align::Center, DIM.a(ink));
                g.text(two, line(13.0), Font::Small, Align::Center, DIM.a(ink));
            }
        }
        bars.iter().filter(|b| b.inside).for_each(mark);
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

    fn draw_layout(&self, g: &mut Gfx, accent: Rgba, dx: f32) {
        let l = &self.cfg.layout;
        let hand = self.hand.v;
        let tabs = rect(WAYS.x + dx, WAYS.y, WAYS.w, WAYS.h);
        g.fill(tabs, 12.0, Rgba(1.0, 1.0, 1.0, 0.05));
        let tw = (tabs.w - 6.0) / 2.0;
        g.fill(rect(tabs.x + 3.0 + tw * hand, tabs.y + 3.0, tw, tabs.h - 6.0), 9.0, Rgba(1.0, 1.0, 1.0, 0.11));
        for (i, name) in ["Hazır dizilim", "Elle diz"].into_iter().enumerate() {
            let near = if self.hover == Hit::Way(i) { 1.0 } else { 1.0 - (hand - i as f32).abs() };
            let r = rect(tabs.x + 3.0 + tw * i as f32, tabs.y, tw, tabs.h);
            g.text(name, r, Font::Body, Align::Center, DIM);
            g.text(name, r, Font::Body, Align::Center, TEXT.a(near));
        }

        // Seçime göre değişen satırlar birbirinin içinden geçer.
        let swap = (2.0 * hand - 1.0).abs();
        let manual = hand >= 0.5;
        let third: (String, String) = match (manual, self.sel.min(l.count - 1)) {
            (false, _) => {
                let (strip, around) = (l.placed() as f32 * l.pitch, 2.0 * (l.size.0 + l.size.1));
                let text = format!("{:.2} m, çevre {:.2} m", strip / 1000.0, around / 1000.0);
                ("Şeridin uzunluğu".into(), text.replace('.', ","))
            }
            (_, 0) => ("1. LED, şeridin başı".into(), "–".into()),
            (_, i) if i < l.hand.len() => (format!("{i} ile {} arası", i + 1), cm(l.distance(i))),
            _ => Default::default(),
        };
        let size = format!("{:.1} inç", inches(l.screen)).replace('.', ",");
        let mm = |v: f32| format!("{:.1}", v / 10.0).replace('.', ",");
        let percent = |v: f32| format!("%{:.0}", v * 100.0);
        let rows = [
            ("LED sayısı".to_string(), vec![l.count.to_string()]),
            ("Ekran boyu".to_string(), vec![size]),
            ("Şerit en × boy".to_string(), vec![mm(l.size.0), mm(l.size.1)]),
            ("Derinlik yan / üst".to_string(), vec![percent(l.reach.0), percent(l.reach.1)]),
            (third.0, vec![third.1]),
        ];
        let page = g.alpha;
        for (row, (name, values)) in rows.iter().enumerate() {
            let y = LAY_Y + row as f32 * LAY_H;
            g.alpha = if row == 4 { page * swap } else { page };
            g.text(name, rect(PAD + dx, y, 170.0, LAY_H), Font::Body, Align::Left, TEXT);
            if row == 4 && !manual {
                g.text(&values[0], rect(PAD + dx, y, INNER, LAY_H), Font::Body, Align::Right, DIM);
                continue;
            }
            for ((a, b, hit), value) in Ui::lay_steps(row).into_iter().zip(values) {
                if row == 1 {
                    let real = format!("{} × {} cm", mm(l.screen.0), mm(l.screen.1));
                    g.text(&real, rect(PAD + dx, y, a.x - PAD - 8.0, LAY_H), Font::Small, Align::Right, DIM);
                }
                for (r, d, glyph) in [(a, -1, "\u{E738}"), (b, 1, "\u{E710}")] {
                    self.icon_button(g, rect(r.x + dx, r.y, r.w, r.h), hit(d), glyph, false);
                }
                let r = rect(a.x + a.w + dx, y, b.x - a.x - a.w, LAY_H);
                g.text(value, r, Font::Body, Align::Center, TEXT);
            }
        }
        g.alpha = page;
        let t = rect(PITCH_TRACK.x + dx, PITCH_TRACK.y, PITCH_TRACK.w, PITCH_TRACK.h);
        g.text("Gerçek LED aralığı", rect(t.x, t.y - 25.0, 170.0, 20.0), Font::Body, Align::Left, TEXT);
        let real = format!("{}, metrede {:.0}", cm(l.pitch), 1000.0 / l.pitch);
        g.text(&real, rect(t.x + t.w - 200.0, t.y - 25.0, 200.0, 20.0), Font::Body, Align::Right, DIM);
        self.slider(g, t, self.pitch.v, self.pressed(Hit::Pitch), accent, None);
        // Piyasadaki şeritlerin aralıkları; kaydırıcı bunlara oturur.
        for d in DENSITIES {
            let x = t.x + 7.0 + (t.w - 14.0) * pitch_to_t(1000.0 / d);
            g.fill(rect(x - 0.5, t.y + 13.0, 1.0, 4.0), 0.0, Rgba(1.0, 1.0, 1.0, 0.25));
        }

        for (r, hit) in self.acts() {
            let (name, show) = match hit {
                Hit::Ready => (if manual { "Eşitle" } else { "Baştan diz" }, swap),
                Hit::Flip => ("Yönü çevir", 1.0),
                _ => (if self.taken() { "Geri al" } else { "Prismatik'ten al" }, 1.0),
            };
            let r = rect(r.x + dx, r.y, r.w, r.h).grow(-1.5 * self.pressed(hit));
            g.fill(r, 11.0, Rgba(1.0, 1.0, 1.0, if self.hover == hit { 0.11 } else { 0.06 }));
            g.text(name, r, Font::Body, Align::Center, TEXT.a(show));
        }
        if manual {
            let r = rect(FOLLOW.x + dx, FOLLOW.y, FOLLOW.w, FOLLOW.h);
            g.text("Sonraki LED'ler de kaysın", r, Font::Body, Align::Left, TEXT.a(swap));
            let page = g.alpha;
            g.alpha = page * swap;
            let r = rect(r.x + r.w - 38.0, r.y + r.h / 2.0 - 11.0, 38.0, 22.0);
            self.switch(g, r, self.follow_on.v, self.pressed(Hit::Follow), accent);
            g.alpha = page;
            return;
        }
        let side = |e| match e {
            Edge::Top => "üst",
            Edge::Right => "sağ",
            Edge::Bottom => "alt",
            Edge::Left => "sol",
        };
        let turn = if l.cw { "saat yönünde" } else { "saat yönünün tersine" };
        let note = format!("İlk LED {} kenarda, şerit {turn} ilerliyor", side(l.slot(l.start).edge));
        let r = rect(PAD + dx, 514.0, INNER, 20.0);
        g.text(&note, r, Font::Small, Align::Center, DIM.a(swap));
    }

    fn switch(&self, g: &Gfx, r: Rect, v: f32, push: f32, accent: Rgba) {
        g.fill(r, 11.0, Rgba(1.0, 1.0, 1.0, 0.12));
        g.fill(r, 11.0, accent.a(v));
        let ink = 0.95 - 0.87 * v;
        g.circle(r.x + 11.0 + 16.0 * v, r.y + 11.0, 8.0 - push, Rgba(ink, ink, ink, 1.0));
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
        if let Update::New(v) = &self.update {
            let r = rect(NEWS.x + dx, NEWS.y, NEWS.w, NEWS.h).grow(-1.5 * self.pressed(Hit::Update));
            g.fill(r, 11.0, Rgba(1.0, 1.0, 1.0, if self.hover == Hit::Update { 0.11 } else { 0.06 }));
            g.text(&format!("Hale {v} çıktı, indir"), r, Font::Body, Align::Center, accent);
        }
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
                    let (a, b) = Ui::step_rects(row);
                    let value = match row {
                        0 => self.cfg.port.clone(),
                        1 => ORDERS[self.cfg.order].into(),
                        _ => {
                            let (i, rects) = (self.screen(), self.screens.iter().map(|s| s.rect).collect::<Vec<_>>());
                            if let Some([x, y0, w, h]) = rects.get(i) {
                                let main = if (*x, *y0) == (0.0, 0.0) { "birincil, " } else { "" };
                                let r = rect(PAD + dx, y, a.x - PAD - 8.0, SET_H);
                                g.text(&format!("{main}{w} × {h}"), r, Font::Small, Align::Right, DIM);
                            }
                            place_name(&rects, i)
                        }
                    };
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
                    self.switch(g, r, v, self.pressed(Hit::Toggle(row - 4)), accent);
                }
            }
        }

        let y = VERSION_Y;
        g.fill(rect(PAD + dx, y, INNER, 1.0), 0.0, Rgba(1.0, 1.0, 1.0, 0.05));
        g.text(&format!("Sürüm {VERSION}"), rect(PAD + dx, y, 150.0, SET_H), Font::Body, Align::Left, TEXT);
        let (state, color, glyph) = match &self.update {
            Update::Checking => ("Denetleniyor".to_string(), DIM, ""),
            Update::Current => ("Güncel".to_string(), DIM, "\u{E72C}"),
            Update::New(v) => (format!("{v} çıktı, indir"), accent, "\u{E896}"),
            Update::Failed => ("Denetlenemedi".to_string(), WARN, "\u{E72C}"),
        };
        g.text(&state, rect(PAD + dx, y, INNER - 36.0, SET_H), Font::Body, Align::Right, color);
        if !glyph.is_empty() {
            self.icon_button(g, rect(W - PAD - 30.0 + dx, y + 4.0, 30.0, 30.0), Hit::Update, glyph, false);
        }
    }
}

/// Önizlemede bir LED ya da boş yuva.
struct Bar {
    x: f32,
    y: f32,
    tall: bool,
    color: [f32; 3],
    on: f32,
    near: f32,
    show: f32,
    /// Ekranın üzerine konmuş; monitörden sonra çizilir.
    inside: bool,
}

/// Prismatik kuruluysa oradaki dizilim; dosyalar yalnızca okunur.
fn prismatik() -> Option<(usize, Layout)> {
    let rects: Vec<_> = screens().iter().map(|s| s.rect).collect();
    Config::from_prismatik(&rects, size_mm)
}

/// Ekranın köşegeni.
fn inches(size: (f32, f32)) -> f32 {
    size.0.hypot(size.1) / 25.4
}

fn cm(mm: f32) -> String {
    format!("{:.2} cm", mm / 10.0).replace('.', ",")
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