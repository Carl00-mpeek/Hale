//! Işık motoru: hedef renkleri hesaplar, yumuşatır ve şeride yollar.
//! Kendi iş parçacığında çalışır; arayüz kapalıyken de sürer.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND};

use crate::capture::{average, Bars, Capture};
use crate::config::{kelvin, Config, Mode, ORDERS};
use crate::serial::{packet, Serial};
use crate::update::Update;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Link {
    Connecting,
    Ready,
    Busy,
    Missing,
    Failed,
}

pub struct Shared {
    pub cfg: Config,
    /// Arayüzdeki önizleme: algısal (gama öncesi) renkler.
    pub leds: Vec<[f32; 3]>,
    pub link: Link,
    pub update: Update,
    /// Önizleme ya da durum her değiştiğinde artar.
    pub seq: u64,
    /// Yerleşim düzenlenirken şeritte görünen renkler.
    pub test: Option<Vec<[f32; 3]>>,
    pub locked: bool,
    pub screen_off: bool,
    pub asleep: bool,
    pub quit: bool,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();

pub fn init(cfg: Config) {
    let leds = vec![[0.0; 3]; cfg.zones.len()];
    let _ = SHARED.set(Mutex::new(Shared {
        cfg,
        leds,
        link: Link::Connecting,
        update: Update::Checking,
        seq: 0,
        test: None,
        locked: false,
        screen_off: false,
        asleep: false,
        quit: false,
    }));
}

pub fn shared() -> MutexGuard<'static, Shared> {
    SHARED.get().expect("init çağrılmadı").lock().unwrap_or_else(|e| e.into_inner())
}

pub fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|o| {
        let k = ((h + o).rem_euclid(1.0) * 6.0 - 3.0).abs() - 1.0;
        v * (1.0 - s + s * k.clamp(0.0, 1.0))
    })
}

fn white(temp: f32) -> [f32; 3] {
    // Tanner Helland yaklaşımı; 6500K tam nötr olacak şekilde oranlanır.
    let at = |k: f32| {
        let t = k / 100.0;
        [255.0, 99.47 * t.ln() - 161.12, 138.52 * (t - 10.0).ln() - 305.04]
    };
    let (a, n) = (at(kelvin(temp)), at(6500.0));
    [0, 1, 2].map(|i| (a[i] / n[i]).clamp(0.0, 1.0))
}

fn saturate(c: [f32; 3], amount: f32) -> [f32; 3] {
    let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    c.map(|v| (l + (v - l) * amount).clamp(0.0, 1.0))
}

fn to_bytes(c: &[f32; 3], cfg: &Config) -> [u8; 3] {
    [0, 1, 2].map(|i| (c[i].powf(cfg.gamma) * cfg.balance[i] * 255.0).round() as u8)
}

pub fn run() {
    let mut cap: Option<((usize, String), Capture)> = None;
    let mut cap_retry = Instant::now();
    let mut bars = Bars::default();
    let mut serial: Option<(String, Serial)> = None;
    let mut serial_retry = Instant::now();
    let mut tried = String::new();
    let mut cur: Vec<[f32; 3]> = Vec::new();
    let mut sent: Vec<u8> = Vec::new();
    let mut sent_at = Instant::now();
    let (mut wire_n, mut hold) = (0usize, 0);
    let mut phase = 0.0f32;
    let mut last = Instant::now();

    loop {
        let start = Instant::now();
        let dt = (start - last).as_secs_f32().min(0.1);
        last = start;

        let (cfg, test, lit, quit) = {
            let s = shared();
            let lit = (s.cfg.on || s.test.is_some()) && !s.locked && !s.screen_off && !s.asleep;
            (s.cfg.clone(), s.test.clone(), lit, s.quit)
        };
        // Şerit yazılımı sabit sayıda LED bekler: yerleşmemiş olanlara da siyah gider.
        // Sayı azaldığında artanlar yanık kalmasın diye birkaç kare eski boyda sürer.
        let n = cfg.zones.len();
        let total = cfg.layout.count.max(n);
        if total >= wire_n || hold == 0 {
            wire_n = total;
            hold = 5;
        } else {
            hold -= 1;
        }
        if quit {
            if let Some((_, port)) = &serial {
                let black = packet(&vec![[0; 3]; wire_n], "RGB");
                for _ in 0..2 {
                    let _ = port.send(&black);
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            return;
        }
        cur.resize(n, [0.0; 3]);

        // 1) Hedef renkler. `None`: elde yeni bilgi yok, olduğun yerde kal.
        let mut target = Some(vec![[0.0f32; 3]; n]);
        if let (true, Some(test)) = (lit, &test) {
            target = Some((0..n).map(|i| test.get(i).copied().unwrap_or_default()).collect());
        } else if lit {
            target = match cfg.mode {
                Mode::Screen => {
                    if cap.as_ref().is_some_and(|((m, id), _)| *m != cfg.monitor || *id != cfg.monitor_id) {
                        cap = None;
                        cap_retry = start;
                    }
                    if cap.is_none() && start >= cap_retry {
                        let new = Capture::new(cfg.monitor, &cfg.monitor_id).ok();
                        cap = new.map(|c| ((cfg.monitor, cfg.monitor_id.clone()), c));
                        cap_retry = start + Duration::from_millis(500);
                    }
                    if cap.as_mut().is_some_and(|(_, c)| c.grab().is_err()) {
                        cap = None;
                    }
                    cap.as_ref().filter(|(_, c)| !c.pixels.is_empty()).map(|(_, c)| {
                        let bar = if cfg.skip_bars { bars.update(&c.pixels, c.w, c.h) } else { 0.0 };
                        cfg.zones
                            .iter()
                            .map(|z| saturate(average(&c.pixels, c.w, c.h, z, bar), cfg.vivid * 2.0))
                            .collect()
                    })
                }
                Mode::Color => Some(vec![hsv(cfg.hue, cfg.sat, 1.0); n]),
                Mode::Flow => {
                    phase = (phase + dt * (0.01 + 0.4 * cfg.speed * cfg.speed)).fract();
                    Some((0..n).map(|i| hsv(phase + cfg.spread * i as f32 / n as f32, 0.9, 1.0)).collect())
                }
            };
        }
        if !lit || cfg.mode != Mode::Screen {
            cap = None;
        }

        // 2) Yumuşatma ve ortak ayarlar
        let tau = if test.is_some() {
            0.03
        } else if lit && cfg.mode == Mode::Screen {
            0.005 + 0.6 * cfg.smooth * cfg.smooth
        } else {
            0.09
        };
        let step = 1.0 - (-dt / tau).exp();
        let bright = if test.is_some() { cfg.bright.max(0.3) } else { cfg.bright };
        let tint = white(cfg.temp).map(|w| w * bright);
        if let Some(target) = target {
            for (c, t) in cur.iter_mut().zip(&target) {
                for i in 0..3 {
                    c[i] += (t[i] * tint[i] - c[i]) * step;
                    if c[i] < 0.0005 {
                        c[i] = 0.0;
                    }
                }
            }
        }

        // 3) Seri port
        if serial.as_ref().is_some_and(|(p, _)| *p != cfg.port) {
            serial = None;
        }
        if serial.is_none() && (start >= serial_retry || tried != cfg.port) {
            tried = cfg.port.clone();
            let link = match Serial::open(&cfg.port, cfg.baud) {
                Ok(s) => {
                    serial = Some((cfg.port.clone(), s));
                    sent.clear();
                    Link::Ready
                }
                Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Link::Busy,
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Link::Missing,
                Err(_) => Link::Failed,
            };
            set_link(link);
            serial_retry = Instant::now() + Duration::from_secs(1);
        }
        let mut bytes: Vec<[u8; 3]> = cur.iter().map(|c| to_bytes(c, &cfg)).collect();
        bytes.resize(wire_n, [0; 3]);
        let data = packet(&bytes, ORDERS[cfg.order]);
        if let Some((_, port)) = &serial {
            // Değişmese de arada bir yolla: bazı yazılımlar sessizlikte söner.
            if data != sent || sent_at.elapsed() > Duration::from_millis(500) {
                if port.send(&data).is_ok() {
                    sent_at = Instant::now();
                    sent.clone_from(&data);
                } else {
                    serial = None;
                    serial_retry = Instant::now() + Duration::from_secs(1);
                    set_link(Link::Failed);
                }
            }
        }

        // 4) Önizleme
        {
            let mut s = shared();
            let moved = s.leds.len() != n
                || s.leds.iter().zip(&cur).any(|(a, b)| (0..3).any(|i| (a[i] - b[i]).abs() > 0.002));
            if moved {
                s.leds.clone_from(&cur);
                s.seq += 1;
            }
        }

        // Paketin hattan geçme süresi + şeridin kendini yenilemesi için boşluk.
        let wire = data.len() as f32 * 10.0 / cfg.baud as f32 + 0.004;
        let dark = !lit && cur.iter().all(|c| *c == [0.0; 3]);
        let tick = Duration::from_secs_f32(wire.max(if dark { 0.05 } else { 0.0165 }));
        std::thread::sleep(tick.saturating_sub(start.elapsed()));
    }
}

fn set_link(link: Link) {
    let mut s = shared();
    if s.link != link {
        s.link = link;
        s.seq += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(hsv(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        let g = hsv(1.0 / 3.0, 1.0, 1.0);
        assert!(g[1] > 0.99 && g[0] < 0.01 && g[2] < 0.01);
        assert_eq!(white(1.0), [1.0; 3]);
        let w = white(0.0);
        assert!(w[0] > w[1] && w[1] > w[2] && w[2] > 0.1);
    }
}
