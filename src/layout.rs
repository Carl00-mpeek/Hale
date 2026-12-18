//! LED'lerin monitör çevresindeki gerçek dizilimi. Ölçüler milimetredir:
//! ekranın boyu EDID'den, iki LED arası şeridin kendisinden gelir.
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

#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// Şeritteki toplam LED. Yerleşmemiş olanlar zincirin sonunda sönük kalır.
    pub count: usize,
    pub pitch: f32,
    pub size: (f32, f32),
    pub lit: Vec<bool>,
    /// Zincirin ilk LED'inin yuvası ve ilerlediği yön.
    pub start: usize,
    pub cw: bool,
}

impl Layout {
    /// Hazır dizilim: alt kenarın ortasından iki yana, sığmayanlar yanlardan yukarı.
    pub fn new(count: usize, pitch: f32, size: (f32, f32)) -> Layout {
        Layout::around(count, pitch, size, Slot { edge: Edge::Bottom, at: 0.5 }, false)
    }

    /// `mid`i ortalayan tek parça şerit.
    fn around(count: usize, pitch: f32, size: (f32, f32), mid: Slot, cw: bool) -> Layout {
        let mut l = Layout { count, pitch, size, lit: Vec::new(), start: 0, cw };
        l.lit = vec![false; l.total()];
        l.start = l.nearest(mid);
        l.lit[l.start] = true;
        l.fit();
        l
    }

    /// Başka programdan gelen bölgeler yalnızca ekran kesridir; şeridin yerini,
    /// yönünü ve sayısını alır, LED'leri gerçek aralığıyla yeniden dizer.
    pub fn from_zones(zones: &[Zone], size: (f32, f32)) -> Layout {
        let slots: Vec<Slot> = zones.iter().map(zone_slot).collect();
        let len = |e| if matches!(e, Edge::Top | Edge::Bottom) { size.0 } else { size.1 };
        let mut gaps: Vec<f32> = slots
            .windows(2)
            .filter(|p| p[0].edge == p[1].edge)
            .map(|p| (p[0].at - p[1].at).abs() * len(p[0].edge))
            .filter(|g| *g > 1.0)
            .collect();
        gaps.sort_by(f32::total_cmp);
        let pitch = gaps.get(gaps.len() / 2).map_or(1000.0 / 60.0, |g| snap(*g, 0.12));
        // Şerit çevreye sığmıyorsa aralık yanlıştır.
        let around = 2.0 * (size.0 + size.1);
        let pitch = pitch.min(around * 0.96 / zones.len().max(1) as f32).clamp(PITCH.0, PITCH.1);
        let pos = |s: &Slot| perimeter(*s, size);
        let turn: f32 = slots
            .windows(2)
            .map(|p| (pos(&p[1]) - pos(&p[0]) + around / 2.0).rem_euclid(around) - around / 2.0)
            .sum();
        let mid = slots.get(slots.len() / 2).copied().unwrap_or(Slot { edge: Edge::Bottom, at: 0.5 });
        Layout::around(zones.len().clamp(1, MAX_COUNT), pitch, size, mid, turn > 0.0)
    }

    /// Kayıttan. Yuva sayısı tutmuyorsa (elle değişmiş dosya) hazır dizilim.
    pub fn restore(count: usize, pitch: f32, size: (f32, f32), lit: Vec<bool>, start: usize, cw: bool) -> Layout {
        let count = count.clamp(1, MAX_COUNT);
        let pitch = if pitch.is_finite() { pitch.clamp(PITCH.0, PITCH.1) } else { 1000.0 / 60.0 };
        let ok = |v: f32| v.is_finite() && (50.0..5000.0).contains(&v);
        let size = if ok(size.0) && ok(size.1) { size } else { (531.0, 299.0) };
        let mut l = Layout { count, pitch, size, lit, start, cw };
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
                let len = if k % 2 == 0 { self.size.0 } else { self.size.1 };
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
        let len = if k % 2 == 0 { self.size.0 } else { self.size.1 };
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
    }

    /// Aralık ya da ekran boyu değişti: LED'ler aynı yerlerde kalacak şekilde yeniden diz.
    pub fn remake(&self, pitch: f32, size: (f32, f32)) -> Layout {
        let mut l = Layout { pitch: pitch.clamp(PITCH.0, PITCH.1), size, ..self.clone() };
        l.lit = (0..l.total()).map(|i| self.lit[self.nearest(l.slot(i))]).collect();
        l.start = l.nearest(self.slot(self.start));
        l.lit[l.start] = true;
        l.fit();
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
        self.chain()
            .into_iter()
            .map(|i| {
                let s = self.slot(i);
                let (w, h) = match s.edge {
                    Edge::Top | Edge::Bottom => (self.pitch / self.size.0, 0.14),
                    _ => (0.10, self.pitch / self.size.1),
                };
                let (x, y) = s.xy();
                let fit = |c: f32, len: f32| (c - len / 2.0).clamp(0.0, (1.0 - len).max(0.0));
                Zone { x: fit(x, w), y: fit(y, h), w: w.min(1.0), h: h.min(1.0) }
            })
            .collect()
    }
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
    let at = if k % 2 == 0 { z.x + z.w / 2.0 } else { z.y + z.h / 2.0 };
    Slot { edge: EDGES[k], at: at.clamp(0.0, 1.0) }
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

    #[test]
    fn zones_import() {
        let l = Layout::new(60, P60, S24);
        let back = Layout::from_zones(&l.zones(), S24);
        assert_eq!((back.count, back.pitch, back.cw), (60, P60, false));
        assert!(back.start.abs_diff(l.start) <= 1);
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
