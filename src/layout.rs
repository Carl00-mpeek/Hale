//! LED'lerin monitör çevresindeki gerçek dizilimi. Ölçüler milimetredir:
//! ekranın boyu EDID'den, iki LED arası şeridin kendisinden gelir.
//!
//! Şerit çoğunlukla ekranın tam kenarında değil, arkasında daha küçük bir
//! dikdörtgende (`size`) durur. Bu dikdörtgen ekranın tamamına karşılık gelir.
//!
//! Çevre, LED aralığı kadar arayla yuvalara bölünür. Yuvalar sol üstten
//! başlayıp saat yönünde numaralanır; hangilerinde LED olduğu `lit`te durur.

use crate::config::Zone;

/// Piyasadaki şeritlerin metredeki LED sayısı.
pub const DENSITIES: [f32; 7] = [30.0, 48.0, 60.0, 74.0, 96.0, 120.0, 144.0];
pub const MAX_COUNT: usize = 400;
pub const PITCH: (f32, f32) = (6.0, 60.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    Top,
    Right,
    Bottom,
    Left,
}

/// Okuma derinliği baştan: yanlarda ve üstte, altta. Sınırları ikisinde de aynı.
const REACH: (f32, f32) = (0.12, 0.15);
const REACHES: (f32, f32) = (0.03, 0.5);

impl Edge {
    /// Yatay kenar mı.
    pub fn flat(self) -> bool {
        matches!(self, Edge::Top | Edge::Bottom)
    }
}

const EDGES: [Edge; 4] = [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left];

/// Yuvanın yeri. `at`: yatay kenarda soldan, dikey kenarda üstten 0..1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Slot {
    pub edge: Edge,
    pub at: f32,
}

impl Slot {
    /// Ekran üzerindeki nokta, 0..1.
    pub fn xy(self) -> (f32, f32) {
        match self.edge {
            Edge::Top => (self.at, 0.0),
            Edge::Right => (1.0, self.at),
            Edge::Bottom => (self.at, 1.0),
            Edge::Left => (0.0, self.at),
        }
    }
}

/// Elle dizilen LED: ekranın çevresinde sol üstten saat yönünde yeri ve
/// kenardan içeri derinliği, mm.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Led {
    pub at: f32,
    pub depth: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// Şeritteki toplam LED. Yerleşmemiş olanlar zincirin sonunda sönük kalır.
    pub count: usize,
    pub pitch: f32,
    /// Şeridin dolaştığı dikdörtgen; bütün hesap bununla yapılır.
    pub size: (f32, f32),
    /// Ekranın kendisi.
    pub screen: (f32, f32),
    /// LED'lerin kenardan içeri ne kadar okuduğu: yanlarda ekran eninin,
    /// üstte ve altta boyunun payı.
    pub reach: (f32, f32),
    pub lit: Vec<bool>,
    /// Zincirin ilk LED'inin yuvası ve ilerlediği yön.
    pub start: usize,
    pub cw: bool,
    /// Elle dizilim açık mı ve şerit sırasıyla LED'lerin yeri. Hazır dizilime
    /// dönülünce de saklanır; hiç açılmadıysa boştur.
    pub manual: bool,
    pub hand: Vec<Led>,
}

impl Layout {
    /// Hazır dizilim: alt kenarın ortasından iki yana, sığmayanlar yanlardan yukarı.
    pub fn new(count: usize, pitch: f32, size: (f32, f32)) -> Layout {
        Layout::around(count, pitch, size, Slot { edge: Edge::Bottom, at: 0.5 }, false)
    }

    /// `mid`i ortalayan tek parça şerit.
    fn around(count: usize, pitch: f32, size: (f32, f32), mid: Slot, cw: bool) -> Layout {
        let mut l = Layout { count, pitch, size, screen: size, reach: REACH, lit: Vec::new(), start: 0, cw, manual: false, hand: Vec::new() };
        l.lit = vec![false; l.total()];
        l.start = l.nearest(mid);
        l.lit[l.start] = true;
        l.fit();
        l
    }

    /// Başka programda dizilmiş bölgeler. Yatay ve dikey aralıklar ayrı ayrı gerçek
    /// LED aralığına denk getirilir; şeridin dolaştığı dikdörtgen buradan çıkar.
    /// Elle dizilim bölgelerin tam yerini, hazır dizilim en yakın yuvaları alır.
    pub fn from_zones(zones: &[Zone], screen: (f32, f32)) -> Layout {
        let zones = &zones[..zones.len().min(MAX_COUNT)];
        let slots: Vec<Slot> = zones.iter().map(zone_slot).collect();
        let gap = |flat: bool| {
            let pairs = slots.windows(2).filter(|p| p[0].edge == p[1].edge && p[0].edge.flat() == flat);
            let mut gaps: Vec<f32> = pairs.map(|p| (p[0].at - p[1].at).abs()).filter(|g| *g > 0.002).collect();
            gaps.sort_by(f32::total_cmp);
            (gaps.len() > 2).then(|| gaps[gaps.len() / 2])
        };
        let (across, down) = (gap(true), gap(false));
        let pitch = across.map(|g| g * screen.0).or(down.map(|g| g * screen.1)).map_or(1000.0 / 60.0, |g| snap(g, 0.12));
        // Şerit çevreye sığmıyorsa aralık yanlıştır.
        let most = 2.0 * (screen.0 + screen.1) * 0.96 / zones.len().max(1) as f32;
        let pitch = pitch.min(most).clamp(PITCH.0, PITCH.1);
        let side = |gap: Option<f32>, len: f32| {
            let k = gap.map_or(1.0, |g| pitch / (g * len)).clamp(0.6, 1.3);
            if (k - 1.0).abs() < 0.03 { len } else { (len * k).round() }
        };
        let size = (side(across, screen.0), side(down, screen.1));

        let around = 2.0 * (size.0 + size.1);
        let pos = |s: &Slot| perimeter(*s, size);
        let turn: f32 = slots
            .windows(2)
            .map(|p| (pos(&p[1]) - pos(&p[0]) + around / 2.0).rem_euclid(around) - around / 2.0)
            .sum();
        let mid = slots.get(slots.len() / 2).copied().unwrap_or(Slot { edge: Edge::Bottom, at: 0.5 });
        let mut l = Layout::around(zones.len().max(1), pitch, size, mid, turn > 0.0);
        l.screen = screen;
        let usual = |flat: bool, or: f32| {
            let deep = zones.iter().zip(&slots).filter(|(_, s)| s.edge.flat() == flat);
            let mut deep: Vec<f32> = deep.map(|(z, _)| if flat { z.h } else { z.w }).collect();
            deep.sort_by(f32::total_cmp);
            deep.get(deep.len() / 2).map_or(or, |d| (d * 100.0).round() / 100.0)
        };
        l.set_reach((usual(false, REACH.0), usual(true, REACH.1)));
        if let Some((start, lit)) = l.follow(&slots) {
            (l.start, l.lit) = (start, lit);
        }
        l.hand = zones.iter().zip(&slots).map(|(z, s)| l.led(*s, zone_depth(z, s.edge, size))).collect();
        l
    }

    pub fn set_reach(&mut self, (x, y): (f32, f32)) {
        let fit = |v: f32, or: f32| if v.is_finite() { v.clamp(REACHES.0, REACHES.1) } else { or };
        self.reach = (fit(x, REACH.0), fit(y, REACH.1));
    }

    /// Verilen yerlere sırayla en yakın yuvalar; iki LED aynı yuvaya düşerse
    /// sonraki bir ilerler. Çevreyi dolanıp başa çarparsa olmaz.
    fn follow(&self, slots: &[Slot]) -> Option<(usize, Vec<bool>)> {
        let n = self.lit.len();
        let mut lit = vec![false; n];
        let start = self.nearest(*slots.first()?);
        let mut last = None;
        for s in slots {
            let mut i = self.nearest(*s);
            if let Some(p) = last {
                let ahead = if self.cw { (i + n - p) % n } else { (p + n - i) % n };
                if ahead == 0 || ahead > n / 2 {
                    i = self.step(p, true);
                }
            }
            if std::mem::replace(&mut lit[i], true) {
                return None;
            }
            last = Some(i);
        }
        Some((start, lit))
    }
    /// Kayıttan. Yuva sayısı tutmuyorsa (elle değişmiş dosya) hazır dizilim.
    pub fn restore(count: usize, pitch: f32, size: (f32, f32), lit: Vec<bool>, start: usize, cw: bool) -> Layout {
        let count = count.clamp(1, MAX_COUNT);
        let pitch = if pitch.is_finite() { pitch.clamp(PITCH.0, PITCH.1) } else { 1000.0 / 60.0 };
        let ok = |v: f32| v.is_finite() && (50.0..5000.0).contains(&v);
        let size = if ok(size.0) && ok(size.1) { size } else { (531.0, 299.0) };
        let mut l = Layout { count, pitch, size, screen: size, reach: REACH, lit, start, cw, manual: false, hand: Vec::new() };
        if l.lit.len() != l.total() || l.placed() == 0 || l.placed() > count || !l.lit.get(start).is_some_and(|b| *b) {
            l = Layout::new(count, pitch, size);
        }
        l
    }

    /// Kenarlardaki yuva sayıları.
    fn sides(&self) -> [usize; 4] {
        let n = |len: f32| ((len / self.pitch + 0.1) as usize).max(1);
        let (w, h) = (n(self.size.0), n(self.size.1));
        [w, h, w, h]
    }

    pub fn total(&self) -> usize {
        self.sides().iter().sum()
    }

    pub fn placed(&self) -> usize {
        self.lit.iter().filter(|l| **l).count()
    }

    pub fn slot(&self, mut i: usize) -> Slot {
        let sides = self.sides();
        for (k, edge) in EDGES.into_iter().enumerate() {
            if i < sides[k] {
                let len = if k.is_multiple_of(2) { self.size.0 } else { self.size.1 };
                // Yuvalar kenara ortalanır, araları tam şerit aralığı kadardır.
                let at = 0.5 + (i as f32 - (sides[k] - 1) as f32 / 2.0) * self.pitch / len;
                return Slot { edge, at: if k < 2 { at } else { 1.0 - at } };
            }
            i -= sides[k];
        }
        Slot { edge: Edge::Left, at: 0.0 }
    }

    pub fn nearest(&self, s: Slot) -> usize {
        let sides = self.sides();
        let k = s.edge as usize;
        let len = if k.is_multiple_of(2) { self.size.0 } else { self.size.1 };
        let at = if k < 2 { s.at } else { 1.0 - s.at };
        let i = ((at - 0.5) * len / self.pitch + (sides[k] - 1) as f32 / 2.0).round();
        sides[..k].iter().sum::<usize>() + i.clamp(0.0, (sides[k] - 1) as f32) as usize
    }

    fn step(&self, i: usize, forward: bool) -> usize {
        let n = self.lit.len();
        if forward == self.cw {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }
    }

    /// LED'li yuvalar, şeritteki sırayla.
    pub fn chain(&self) -> Vec<usize> {
        let mut i = self.start;
        let mut out = Vec::with_capacity(self.count);
        for _ in 0..self.lit.len() {
            if self.lit[i] {
                out.push(i);
            }
            i = self.step(i, true);
        }
        out
    }

    /// Yerleşen LED sayısını `count`a getirir; iki uçtan eşit uzatır ya da kısaltır.
    fn fit(&mut self) {
        let want = self.count.min(self.lit.len());
        let mut front = false;
        while self.placed() != want {
            let chain = self.chain();
            let last = chain[chain.len() - 1];
            if chain.len() > want {
                if front {
                    self.lit[self.start] = false;
                    self.start = chain[1];
                } else {
                    self.lit[last] = false;
                }
            } else {
                let (before, after) = (self.step(self.start, false), self.step(last, true));
                if front && !self.lit[before] {
                    self.lit[before] = true;
                    self.start = before;
                } else {
                    let mut i = after;
                    while self.lit[i] {
                        i = self.step(i, true);
                    }
                    self.lit[i] = true;
                }
            }
            front = !front;
        }
    }

    pub fn set_count(&mut self, count: usize) {
        self.count = count.clamp(1, MAX_COUNT);
        self.fit();
        self.fit_hand();
    }

    /// Aralık ya da ekran boyu değişti: LED'ler aynı yerlerde kalacak şekilde yeniden diz.
    pub fn remake(&self, pitch: f32, size: (f32, f32)) -> Layout {
        let mut l = Layout { pitch: pitch.clamp(PITCH.0, PITCH.1), size, ..self.clone() };
        l.lit = (0..l.total()).map(|i| self.lit[self.nearest(l.slot(i))]).collect();
        l.start = l.nearest(self.slot(self.start));
        l.lit[l.start] = true;
        l.fit();
        if let Some(first) = self.hand.first() {
            // Gerçek aralıktaki LED'ler yeni aralığa geçer, elle değiştirilenler kalır.
            l.hand[0].at = perimeter(along(first.at, self.size), size);
            for i in 1..l.hand.len() {
                let gap = self.gap(i);
                let gap = if (gap - self.pitch).abs() < 0.05 { l.pitch } else { gap };
                l.hand[i].at = l.wrap(l.hand[i - 1].at + gap * l.way());
            }
            let deepest = size.0.min(size.1) / 2.0;
            l.hand.iter_mut().for_each(|h| h.depth = h.depth.min(deepest));
        }
        l
    }

    /// Yuvaya LED koyar. Şerit bittiyse `keep` dışındaki uzak uçtan alır:
    /// şerit kayar gibi olur, sayı değişmez.
    pub fn put(&mut self, i: usize, keep: &[bool]) {
        if self.lit[i] {
            return;
        }
        if self.placed() >= self.count {
            let chain = self.chain();
            let n = self.lit.len();
            let far = |e: usize| {
                let d = e.abs_diff(i);
                d.min(n - d)
            };
            let ends = [chain[0], chain[chain.len() - 1]];
            let Some(e) = ends.into_iter().filter(|e| !keep[*e]).max_by_key(|e| far(*e)) else { return };
            self.lit[i] = true;
            self.take(e);
        }
        self.lit[i] = true;
        if self.step(i, true) == self.start && !self.lit[self.step(i, false)] {
            self.start = i;
        }
    }

    /// Yuvadaki LED'i kaldırır; en az biri kalır.
    pub fn take(&mut self, i: usize) {
        if !self.lit[i] || self.placed() == 1 {
            return;
        }
        self.lit[i] = false;
        while !self.lit[self.start] {
            self.start = self.step(self.start, true);
        }
    }

    /// Şeridin öteki ucu ilk LED olur.
    pub fn flip(&mut self) {
        if let Some(last) = self.chain().last() {
            self.start = *last;
            self.cw = !self.cw;
            self.hand.reverse();
        }
    }

    fn around_mm(&self) -> f32 {
        2.0 * (self.size.0 + self.size.1)
    }

    fn wrap(&self, at: f32) -> f32 {
        let at = at.rem_euclid(self.around_mm());
        if at < self.around_mm() { at } else { 0.0 }
    }

    fn way(&self) -> f32 {
        if self.cw { 1.0 } else { -1.0 }
    }

    /// Çevrede `a`dan `b`ye kısa yol, saat yönü artı.
    fn between(&self, a: f32, b: f32) -> f32 {
        let n = self.around_mm();
        (b - a + n / 2.0).rem_euclid(n) - n / 2.0
    }

    /// Elle dizilimi LED sayısına getirir; eklenenler şeridin ucuna gerçek aralıkla gelir.
    fn fit_hand(&mut self) {
        while !self.hand.is_empty() && self.hand.len() < self.count {
            let last = self.hand[self.hand.len() - 1];
            self.hand.push(Led { at: self.wrap(last.at + self.pitch * self.way()), ..last });
        }
        self.hand.truncate(self.count);
    }

    /// Elle dizilimi açar; ilk açılışta hazır dizilimin olduğu yerden başlar.
    pub fn set_manual(&mut self, on: bool) {
        self.manual = on;
        if !on || !self.hand.is_empty() {
            return;
        }
        let chain = self.chain();
        let real = |i: usize| perimeter(self.slot(i), self.size);
        let mut hand = vec![Led { at: real(chain[0]), depth: 0.0 }];
        for p in chain.windows(2) {
            // Köşe dönüşü de şeritte bir aralıktır; yalnızca boş bırakılan yerler farklıdır.
            let gap = if self.step(p[0], true) == p[1] {
                self.pitch * self.way()
            } else {
                self.between(real(p[0]), real(p[1]))
            };
            hand.push(Led { at: hand[hand.len() - 1].at + gap, depth: 0.0 });
        }
        // Köşelerde biriken fark iki uca paylaşılır.
        let mid = chain.len() / 2;
        let off = self.between(hand[mid].at, real(chain[mid]));
        hand.iter_mut().for_each(|h| h.at = self.wrap(h.at + off));
        self.hand = hand;
        self.fit_hand();
    }

    /// Kayıttaki elle dizilim; sayı tutmuyorsa (elle değişmiş dosya) baştan dizilir.
    pub fn restore_hand(&mut self, hand: Vec<Led>, manual: bool) {
        let ok = |h: &Led| h.at.is_finite() && h.depth.is_finite() && h.depth >= 0.0;
        if hand.len() == self.count && hand.iter().all(ok) {
            self.hand = hand.into_iter().map(|h| Led { at: self.wrap(h.at), ..h }).collect();
        }
        self.set_manual(manual);
    }

    /// Elle dizilen LED'in hizasındaki kenar noktası.
    pub fn place(&self, i: usize) -> Slot {
        along(self.hand[i].at, self.size)
    }

    /// Kenardaki noktadan `depth` mm içerisi.
    pub fn led(&self, s: Slot, depth: f32) -> Led {
        Led { at: self.wrap(perimeter(s, self.size)), depth }
    }

    /// Önceki LED'e çevre boyunca uzaklık, mm; geriye konduysa eksi.
    fn gap(&self, i: usize) -> f32 {
        self.between(self.hand[i - 1].at, self.hand[i].at) * self.way()
    }

    /// Önceki LED'le arasındaki gerçek uzaklık, mm.
    pub fn distance(&self, i: usize) -> f32 {
        self.gap(i).hypot(self.hand[i].depth - self.hand[i - 1].depth)
    }

    /// LED'i taşır. `follow` ise sonrakiler aralıklarını bozmadan onunla kayar ve
    /// derinlik değişmez. Komşusuna gerçek aralıktan `near` mm kadar farklıysa ona oturur.
    pub fn move_led(&mut self, i: usize, to: Led, follow: bool, near: f32) {
        let depth = if follow { self.hand[i].depth } else { to.depth };
        let mut at = to.at;
        let next = if follow { None } else { Some(i + 1) };
        for k in [i.checked_sub(1), next].into_iter().flatten() {
            let Some(n) = self.hand.get(k) else { continue };
            let d = self.between(n.at, at);
            if n.depth == depth && (d.abs() - self.pitch).abs() < near {
                at = n.at + self.pitch.copysign(d);
                break;
            }
        }
        let d = self.between(self.hand[i].at, at);
        self.hand[i].depth = depth;
        self.shift(i, d, follow);
    }

    fn shift(&mut self, i: usize, d: f32, follow: bool) {
        let end = if follow { self.hand.len() } else { i + 1 };
        for k in i..end {
            self.hand[k].at = self.wrap(self.hand[k].at + d);
        }
    }

    /// Önceki LED'e uzaklığı bir milimetre değiştirir; gerçek aralığın üstünden atlamaz.
    pub fn nudge(&mut self, i: usize, d: f32, follow: bool) {
        if i == 0 || i >= self.hand.len() {
            return;
        }
        let now = self.distance(i);
        let mut to = if d > 0.0 { (now + 0.01).floor() + 1.0 } else { (now - 0.01).ceil() - 1.0 };
        if (now - self.pitch).abs() > 0.01 && (now < self.pitch) == (to > self.pitch) {
            to = self.pitch;
        }
        let to = to.clamp(1.0, self.around_mm() / 2.0 - 2.0);
        let deep = self.hand[i].depth - self.hand[i - 1].depth;
        let gap = (to * to - deep * deep).max(0.0).sqrt().copysign(self.gap(i));
        self.shift(i, (gap - self.gap(i)) * self.way(), follow);
    }

    /// Bütün aralıkları gerçeğine döndürür, LED'leri kenara alır; ilk LED yerinde kalır.
    pub fn even(&mut self) {
        for i in 0..self.hand.len() {
            self.hand[i].depth = 0.0;
            if i > 0 {
                self.hand[i].at = self.wrap(self.hand[i - 1].at + self.pitch * self.way());
            }
        }
    }

    /// `a`dan `b`ye kısa yoldan geçilen yuvalar (`a` hariç).
    pub fn path(&self, a: usize, b: usize) -> Vec<usize> {
        let n = self.lit.len();
        let fwd = (b + n - a) % n;
        if fwd <= n - fwd {
            (1..=fwd).map(|k| (a + k) % n).collect()
        } else {
            (1..=n - fwd).map(|k| (a + n - k) % n).collect()
        }
    }

    /// Her LED'in ekranda baktığı bölge, şerit sırasıyla.
    pub fn zones(&self) -> Vec<Zone> {
        let zone = |s: Slot, depth: f32| {
            let (w, h) = match s.edge {
                Edge::Top | Edge::Bottom => (self.pitch / self.size.0, self.reach.1),
                _ => (self.reach.0, self.pitch / self.size.1),
            };
            let (x, y) = s.xy();
            let (dx, dy) = (depth / self.size.0, depth / self.size.1);
            let (x, y) = match s.edge {
                Edge::Top => (x, y + dy),
                Edge::Right => (x - dx, y),
                Edge::Bottom => (x, y - dy),
                Edge::Left => (x + dx, y),
            };
            let fit = |c: f32, len: f32| (c - len / 2.0).clamp(0.0, (1.0 - len).max(0.0));
            Zone { x: fit(x, w), y: fit(y, h), w: w.min(1.0), h: h.min(1.0) }
        };
        if self.manual {
            return (0..self.hand.len()).map(|i| zone(self.place(i), self.hand[i].depth)).collect();
        }
        self.chain().into_iter().map(|i| zone(self.slot(i), 0.0)).collect()
    }
}

/// `perimeter`in tersi.
fn along(at: f32, (w, h): (f32, f32)) -> Slot {
    let (edge, at) = if at < w {
        (Edge::Top, at / w)
    } else if at < w + h {
        (Edge::Right, (at - w) / h)
    } else if at < 2.0 * w + h {
        (Edge::Bottom, 1.0 - (at - w - h) / w)
    } else {
        (Edge::Left, 1.0 - (at - 2.0 * w - h) / h)
    };
    Slot { edge, at: at.clamp(0.0, 1.0) }
}
fn perimeter(s: Slot, (w, h): (f32, f32)) -> f32 {
    match s.edge {
        Edge::Top => s.at * w,
        Edge::Right => w + s.at * h,
        Edge::Bottom => w + h + (1.0 - s.at) * w,
        Edge::Left => 2.0 * w + h + (1.0 - s.at) * h,
    }
}

/// Bölgenin dayandığı kenar ve üzerindeki yeri.
fn zone_slot(z: &Zone) -> Slot {
    let gaps = [z.y, 1.0 - z.x - z.w, 1.0 - z.y - z.h, z.x];
    let k = (0..4).min_by(|a, b| gaps[*a].total_cmp(&gaps[*b])).unwrap_or(2);
    let at = if k.is_multiple_of(2) { z.x + z.w / 2.0 } else { z.y + z.h / 2.0 };
    Slot { edge: EDGES[k], at: at.clamp(0.0, 1.0) }
}

/// Kenara dayanmayan bölgenin ortası kenardan kaç mm içeride; dayananlar kenardadır.
fn zone_depth(z: &Zone, edge: Edge, (w, h): (f32, f32)) -> f32 {
    let (gap, half, len) = match edge {
        Edge::Top => (z.y, z.h / 2.0, h),
        Edge::Right => (1.0 - z.x - z.w, z.w / 2.0, w),
        Edge::Bottom => (1.0 - z.y - z.h, z.h / 2.0, h),
        Edge::Left => (z.x, z.w / 2.0, w),
    };
    if gap > 0.02 { (gap + half) * len } else { 0.0 }
}

/// Aralık bilinen bir şeride `tol` oranından yakınsa tam onunkine oturur.
pub fn snap(pitch: f32, tol: f32) -> f32 {
    let best = DENSITIES.map(|d| 1000.0 / d).into_iter().min_by(|a, b| (a - pitch).abs().total_cmp(&(b - pitch).abs()));
    best.filter(|b| (b / pitch - 1.0).abs() <= tol).unwrap_or(pitch)
}

/// EDID'deki görüntü alanı, mm.
pub fn edid_size(e: &[u8]) -> Option<(f32, f32)> {
    if e.len() < 128 || e[..4] != [0, 0xFF, 0xFF, 0xFF] {
        return None;
    }
    // İlk ayrıntılı zamanlama milimetre, 21-22. baytlar santimetre verir.
    let mm = (e[66] as u32 | (e[68] as u32 >> 4) << 8, e[67] as u32 | (e[68] as u32 & 15) << 8);
    let cm = (e[21] as u32 * 10, e[22] as u32 * 10);
    let fine = e[54] != 0 || e[55] != 0;
    [(fine, mm), (true, cm)]
        .into_iter()
        .find(|(ok, s)| *ok && s.0 >= 100 && s.1 >= 60)
        .map(|(_, s)| (s.0 as f32, s.1 as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const S24: (f32, f32) = (531.0, 299.0);
    const P60: f32 = 1000.0 / 60.0;

    #[test]
    fn real_spacing() {
        let l = Layout::new(60, P60, S24);
        assert_eq!((l.total(), l.placed()), (98, 60));
        // Alt kenar dolu, kalanlar yanlarda eşit; üst boş.
        let on = |e| (0..98).filter(|i| l.lit[*i] && l.slot(*i).edge == e).count();
        assert_eq!((on(Edge::Top), on(Edge::Bottom)), (0, 31));
        assert!(on(Edge::Left).abs_diff(on(Edge::Right)) <= 1);
        for p in l.chain().windows(2) {
            let (a, b) = (l.slot(p[0]), l.slot(p[1]));
            if a.edge == b.edge {
                let len = if a.edge == Edge::Bottom { S24.0 } else { S24.1 };
                assert!(((a.at - b.at).abs() * len - P60).abs() < 0.01);
            }
        }
        assert_eq!(l.slot(l.start).edge, Edge::Left);
        (0..98).for_each(|i| assert_eq!(l.nearest(l.slot(i)), i));
    }

    #[test]
    fn drag_slides_strip() {
        let mut l = Layout::new(60, P60, S24);
        let (first, last) = (l.start, *l.chain().last().unwrap());
        let mut keep = vec![false; 98];
        for _ in 0..3 {
            let i = l.step(*l.chain().last().unwrap(), true);
            keep[i] = true;
            l.put(i, &keep);
        }
        assert_eq!(l.placed(), 60);
        assert!(!l.lit[first] && l.lit[last]);
        l.flip();
        assert!(keep[l.start] && l.chain().len() == 60);
        l.take(l.start);
        assert_eq!((l.placed(), l.zones().len()), (59, 59));
        l.set_count(200);
        assert_eq!(l.placed(), 98);
        l.set_count(1);
        assert_eq!(l.chain(), [l.start]);
        assert_eq!(l.path(97, 1), [0, 1]);
        assert_eq!(l.path(1, 97), [0, 97]);
    }

    #[test]
    fn remake_keeps_place() {
        let l = Layout::new(60, P60, S24);
        assert_eq!(l.remake(P60, S24), l);
        let d = l.remake(1000.0 / 144.0, S24);
        assert!(d.placed() == 60 && d.chain().iter().all(|i| d.slot(*i).edge != Edge::Top));
        let few = l.remake(60.0, S24);
        assert_eq!(few.placed(), few.total());
    }

    /// Ekran boyu değişince LED araları mm olarak aynı kalır, bölgeler yeni boya göre hesaplanır.
    #[test]
    fn screen_size_keeps_spacing() {
        let mut l = Layout::new(60, P60, S24);
        l.set_manual(true);
        for k in 5..28 {
            let k = k as f32 / 10.0;
            let d = l.remake(P60, (S24.0 * k, S24.1 * k));
            (1..60).for_each(|i| assert!((d.distance(i) - P60).abs() < 0.05));
            assert!(d.zones().iter().all(|z| z.x >= 0.0 && z.x + z.w <= 1.001 && z.y >= 0.0 && z.y + z.h <= 1.001));
            let bottom = (0..60).find(|i| d.place(*i).edge == Edge::Bottom).unwrap();
            assert!((d.zones()[bottom].w - P60 / (S24.0 * k)).abs() < 0.0001);
            let (a, b) = (l.place(0), d.place(0));
            assert!(a.edge == b.edge && (a.at - b.at).abs() < 0.001);
        }
    }

    #[test]
    fn zones_import() {
        let l = Layout::new(60, P60, S24);
        let back = Layout::from_zones(&l.zones(), S24);
        assert_eq!((back.count, back.pitch, back.cw), (60, P60, false));
        assert!(back.start.abs_diff(l.start) <= 1);
    }

    /// Derinlik bölgeleri içeri uzatır; kenardaki yerleri kıpırdamaz.
    #[test]
    fn reach_grows_inward() {
        let mut l = Layout::new(60, P60, S24);
        for manual in [false, true] {
            l.set_manual(manual);
            l.set_reach((0.03, 0.03));
            let thin = l.zones();
            l.set_reach((9.0, 0.5));
            assert_eq!(l.reach, (0.5, 0.5));
            for (a, b) in thin.iter().zip(l.zones()) {
                let s = zone_slot(a);
                let (was, now, edge) = match s.edge {
                    Edge::Top => (a.h, b.h, b.y),
                    Edge::Bottom => (a.h, b.h, 1.0 - b.y - b.h),
                    Edge::Left => (a.w, b.w, b.x),
                    Edge::Right => (a.w, b.w, 1.0 - b.x - b.w),
                };
                assert!((was - 0.03).abs() < 1e-5 && (now - 0.5).abs() < 1e-5 && edge.abs() < 1e-5);
                let along = if s.edge.flat() { (a.x, b.x) } else { (a.y, b.y) };
                assert_eq!(along.0, along.1);
            }
        }
    }

    /// Gerçek bir şeridin Prismatik'te göz kararı, LED LED ayarlanmış bölgeleri
    /// (1920×1080, 542×305 mm, metrede 60 LED): x, y, en, boy.
    #[test]
    fn hand_tuned_profile() {
        let mut px: Vec<[f32; 4]> = [723, 644, 567, 494, 421, 344, 271, 199, 126].map(|y| [1680.0, y as f32, 240.0, 62.0]).into();
        px.push([1680.0, 54.0, 240.0, 54.0]);
        px.push([1650.0, -8.0, 270.0, 74.0]);
        px.extend([1600, 1550, 1500, 1450, 1400].map(|x| [x as f32, 0.0, 50.0, 150.0]));
        px.extend([1343, 1286, 1229, 1172, 1115, 1058].map(|x| [x as f32, 0.0, 57.0, 150.0]));
        let top = [998, 938, 878, 818, 758, 700, 640, 580, 530, 470, 410, 350, 290, 230, 170, 110];
        px.extend(top.map(|x| [x as f32, 0.0, 60.0, 150.0]));
        px.push([0.0, 96.0, 240.0, 65.0]);
        px.extend([178, 250, 333, 406, 483, 556, 629, 706, 785, 859].map(|y| [0.0, y as f32, 240.0, 55.0]));
        px.push([0.0, 914.0, 150.0, 166.0]);
        px.push([170.0, 914.0, 60.0, 166.0]);
        px.extend([230, 290, 350, 410, 470, 530, 590, 650, 710].map(|x| [x as f32, 895.0, 60.0, 185.0]));
        let zones: Vec<Zone> =
            px.iter().map(|r| Zone { x: r[0] / 1920.0, y: r[1] / 1080.0, w: r[2] / 1920.0, h: r[3] / 1080.0 }).collect();

        let mut l = Layout::from_zones(&zones, (542.0, 305.0));
        assert_eq!((l.count, l.pitch, l.cw, l.size.0, l.screen), (60, P60, false, 542.0, (542.0, 305.0)));
        assert!((230.0..250.0).contains(&l.size.1), "{:?}", l.size);
        assert!((0.12..=0.13).contains(&l.reach.0) && (0.13..=0.18).contains(&l.reach.1), "{:?}", l.reach);
        // Kenar boyunca en büyük ve ortalama sapma, piksel.
        let off = |l: &Layout| {
            let d = l.zones().into_iter().zip(&zones).map(|(a, b)| {
                let s = zone_slot(b);
                let d = if s.edge.flat() { (a.x + a.w / 2.0 - b.x - b.w / 2.0) * 1920.0 } else { (a.y + a.h / 2.0 - b.y - b.h / 2.0) * 1080.0 };
                d.abs()
            });
            let d: Vec<f32> = d.collect();
            (d.iter().cloned().fold(0.0, f32::max), d.iter().sum::<f32>() / 60.0)
        };
        let ready = off(&l);
        l.set_manual(true);
        let hand = off(&l);
        let old = off(&Layout::around(60, P60, (542.0, 305.0), zone_slot(&zones[30]), false));
        println!("{:?} once {old:?} hazir {ready:?} elle {hand:?}", l.size);
        assert!(hand.0 < 1.0 && ready.0 < 60.0 && ready.1 < 25.0, "{ready:?} {hand:?}");
    }

    #[test]
    fn hand_layout() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.02, "{a} {b}");
        for cw in [false, true] {
            let mut l = Layout::new(60, P60, S24);
            if cw {
                l.flip();
            }
            let auto = l.zones();
            l.set_manual(true);
            // Köşeler dahil her aralık şeridin gerçek aralığı, yerler de hemen hemen aynı.
            (1..60).for_each(|i| near(l.distance(i), P60));
            for (a, b) in auto.iter().zip(l.zones()) {
                assert!((a.x - b.x).abs() < 0.06 && (a.y - b.y).abs() < 0.1);
            }
            // Birlikte kayarken yalnızca tutulan LED'in önündeki aralık değişir.
            let to = Led { at: l.hand[20].at + 50.0 * l.way(), depth: 9.0 };
            l.move_led(20, to, true, 4.0);
            near(l.distance(20), P60 + 50.0);
            (1..60).filter(|i| *i != 20).for_each(|i| near(l.distance(i), P60));
            assert_eq!(l.hand[20].depth, 0.0);
            // Sayı ve aralık değişince elle açılan boşluk kalır.
            l.set_count(70);
            let d = l.remake(1000.0 / 96.0, (597.0, 336.0));
            assert_eq!(d.zones().len(), 70);
            (1..70).for_each(|i| near(d.distance(i), if i == 20 { P60 + 50.0 } else { 1000.0 / 96.0 }));
            // Yön dönünce aralıklar LED'lerle birlikte döner.
            l.flip();
            near(l.distance(50), P60 + 50.0);
            l.even();
            (1..70).for_each(|i| near(l.distance(i), P60));
        }
    }

    #[test]
    fn hand_single() {
        let mut l = Layout::new(60, P60, S24);
        l.set_manual(true);
        let (old, next) = (l.hand[30], l.hand[31]);
        // Komşusuna yaklaşınca gerçek aralığa oturur; sonrakiler yerinde kalır.
        l.move_led(30, Led { at: old.at + 2.0, depth: 0.0 }, false, 4.0);
        assert!((l.distance(30) - P60).abs() < 0.02 && l.hand[31] == next);
        l.nudge(30, 1.0, false);
        assert!((l.distance(30) - 17.0).abs() < 0.02 && l.hand[31] == next);
        l.nudge(30, -1.0, true);
        assert!((l.distance(30) - P60).abs() < 0.02);
        l.nudge(30, -1.0, true);
        assert!((l.distance(30) - 16.0).abs() < 0.02);
        // Ekranın ortasına konan LED ortaya bakar.
        l.move_led(30, l.led(Slot { edge: Edge::Bottom, at: 0.5 }, S24.1 / 2.0), false, 4.0);
        let z = l.zones()[30];
        assert!((z.x + z.w / 2.0 - 0.5).abs() < 0.001 && (z.y + z.h / 2.0 - 0.5).abs() < 0.001);
        // Hazır dizilime dönüp gelmek elle yapılanı bozmaz.
        let hand = l.hand.clone();
        l.set_manual(false);
        assert_eq!(l.zones(), Layout::new(60, P60, S24).zones());
        l.set_manual(true);
        assert_eq!(l.hand, hand);
        for e in EDGES {
            let s = Slot { edge: e, at: 0.3 };
            let back = along(perimeter(s, S24), S24);
            assert!(back.edge == e && (back.at - 0.3).abs() < 0.001);
        }
    }

    #[test]
    fn edid() {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        (e[21], e[22]) = (53, 30);
        assert_eq!(edid_size(&e), Some((530.0, 300.0)));
        e[54] = 1;
        (e[66], e[67], e[68]) = (0x13, 0x2B, 0x21);
        assert_eq!(edid_size(&e), Some((531.0, 299.0)));
        assert_eq!(edid_size(&e[..20]), None);
    }
}
