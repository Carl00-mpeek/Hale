//! Ayarlar: exe'nin yanındaki `hale.ini`. İlk açılışta Prismatik'ten alınır.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::layout::{Layout, Led};

pub const ORDERS: [&str; 6] = ["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Screen,
    Color,
    Flow,
}

/// LED'in ekranda baktığı bölge; ekranın 0..1 kesirleri.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub on: bool,
    pub mode: Mode,
    pub bright: f32,
    pub smooth: f32,
    pub vivid: f32,
    pub hue: f32,
    pub sat: f32,
    pub speed: f32,
    pub spread: f32,
    pub temp: f32,
    pub skip_bars: bool,
    pub port: String,
    pub baud: u32,
    pub order: usize,
    /// Ekranın sırası; `monitor_id` bulunamazsa kullanılır.
    pub monitor: usize,
    pub monitor_id: String,
    pub gamma: f32,
    pub balance: [f32; 3],
    /// Bildirimi gösterilmiş son güncelleme; aynısı her açılışta yinelenmesin.
    pub told: String,
    pub layout: Layout,
    /// `layout`tan hesaplanır, şerit sırasıyla.
    pub zones: Vec<Zone>,
}

impl Default for Config {
    fn default() -> Self {
        let layout = Layout::new(60, 1000.0 / 60.0, (531.0, 299.0));
        Config {
            on: true,
            mode: Mode::Screen,
            bright: 1.0,
            smooth: 0.35,
            vivid: 0.5,
            hue: 0.08,
            sat: 0.8,
            speed: 0.3,
            spread: 0.5,
            temp: 1.0,
            skip_bars: true,
            port: "COM3".into(),
            baud: 115_200,
            order: 0,
            monitor: 0,
            monitor_id: String::new(),
            gamma: 2.0,
            balance: [1.0; 3],
            told: String::new(),
            zones: layout.zones(),
            layout,
        }
    }
}

pub fn kelvin(temp: f32) -> f32 {
    2700.0 + 3800.0 * temp
}

fn path() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name("hale.ini")
}

/// Prismatik'in genel ayarları ve son kullanılan profili.
fn prismatik() -> Option<(Sections, Sections)> {
    let dir = PathBuf::from(std::env::var_os("USERPROFILE")?).join("Prismatik");
    let main = sections(&std::fs::read_to_string(dir.join("main.conf")).ok()?);
    let name = get(&main, "General", "ProfileLast").unwrap_or("Lightpack");
    let profile = std::fs::read_to_string(dir.join("Profiles").join(format!("{name}.ini"))).unwrap_or_default();
    Some((main, sections(&profile)))
}

/// Elle ayarlanmış bölgelerin yeri olduğu gibi kalsın diye elle dizilim açılır.
fn tuned(zones: &[Zone], size: (f32, f32)) -> Layout {
    let mut l = Layout::from_zones(zones, size);
    l.set_manual(true);
    l
}

impl Config {
    /// `screens`: monitörlerin masaüstü dikdörtgenleri (x, y, genişlik, yükseklik).
    /// `size`: monitörün gerçek boyu, mm. İkinci değer: yerleşim kayıttan mı geldi.
    pub fn load(screens: &[[f32; 4]], size: impl Fn(usize) -> (f32, f32)) -> (Config, bool) {
        if let Ok(text) = std::fs::read_to_string(path()) {
            let (mut cfg, known) = Config::parse(&text);
            if !known {
                cfg.set_layout(Layout::from_zones(&cfg.zones, size(cfg.monitor)));
                cfg.save();
            }
            return (cfg, known);
        }
        let mut cfg = Config::default();
        let layout = match prismatik() {
            Some((main, profile)) if cfg.import(&main, &profile, screens) => tuned(&cfg.zones, size(cfg.monitor)),
            _ => Layout::new(cfg.layout.count, cfg.layout.pitch, size(cfg.monitor)),
        };
        cfg.set_layout(layout);
        cfg.save();
        (cfg, false)
    }

    /// Prismatik'teki dizilim ve monitörü; diğer ayarlara dokunmaz.
    pub fn from_prismatik(screens: &[[f32; 4]], size: impl Fn(usize) -> (f32, f32)) -> Option<(usize, Layout)> {
        let (main, profile) = prismatik()?;
        let mut c = Config::default();
        c.import(&main, &profile, screens).then(|| (c.monitor, tuned(&c.zones, size(c.monitor))))
    }
    pub fn set_layout(&mut self, layout: Layout) {
        self.zones = layout.zones();
        self.layout = layout;
    }

    /// Dönen değer: LED bölgeleri de alındı mı.
    fn import(&mut self, main: &Sections, profile: &Sections, screens: &[[f32; 4]]) -> bool {
        fn num<T: std::str::FromStr>(s: &Sections, sec: &str, key: &str) -> Option<T> {
            get(s, sec, key)?.parse().ok()
        }
        if let Some(p) = get(main, "Adalight", "SerialPort") {
            self.port = p.into();
        }
        self.baud = num(main, "Adalight", "BaudRate").unwrap_or(self.baud);
        if let Some(i) = get(main, "Adalight", "ColorSequence").and_then(|s| ORDERS.iter().position(|o| *o == s)) {
            self.order = i;
        }
        if let Some(b) = num::<f32>(profile, "Device", "Brightness") {
            self.bright = (b / 100.0).clamp(0.0, 1.0);
        }
        self.gamma = num::<f32>(profile, "Device", "Gamma").unwrap_or(self.gamma).clamp(1.0, 4.0);
        if get(profile, "Grab", "IsApplyColorTemperatureEnabled") == Some("true") {
            if let Some(k) = num::<f32>(profile, "Grab", "ColorTemperature") {
                self.temp = ((k - 2700.0) / 3800.0).clamp(0.0, 1.0);
            }
        }

        let count = num(main, "Adalight", "NumberOfLeds").unwrap_or(0usize);
        let mut rects = Vec::new();
        for i in 1..=count {
            let sec = format!("LED_{i}");
            let pair = |key| {
                let v = get(profile, &sec, key)?;
                let v = v.split_once('(')?.1.trim_end_matches(')');
                let (a, b) = v.split_once(' ')?;
                Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))
            };
            let (Some((x, y)), Some((w, h))) = (pair("Position"), pair("Size")) else { return false };
            rects.push([x, y, w, h]);
        }
        let Some(first) = rects.first() else { return false };
        for (c, key) in ["CoefRed", "CoefGreen", "CoefBlue"].into_iter().enumerate() {
            self.balance[c] = num::<f32>(profile, "LED_1", key).unwrap_or(1.0).clamp(0.0, 1.0);
        }
        // Bölgeler hangi monitördeyse ona göre kesre çevir.
        let (cx, cy) = (first[0] + first[2] / 2.0, first[1] + first[3] / 2.0);
        let hit = screens
            .iter()
            .position(|s| cx >= s[0] && cx < s[0] + s[2] && cy >= s[1] && cy < s[1] + s[3]);
        self.monitor = hit.unwrap_or(0);
        let Some(s) = screens.get(self.monitor) else { return false };
        self.zones = rects
            .iter()
            .map(|r| Zone { x: (r[0] - s[0]) / s[2], y: (r[1] - s[1]) / s[3], w: r[2] / s[2], h: r[3] / s[3] })
            .collect();
        true
    }

    /// İkinci değer: dosyada LED yerleşimi var mıydı.
    fn parse(text: &str) -> (Config, bool) {
        let mut c = Config::default();
        let (mut count, mut pitch, mut size, mut first, mut cw) = (60, 1000.0 / 60.0, (0.0, 0.0), 0, false);
        let (mut lit, mut strip) = (Vec::new(), None);
        let mut reach = None;
        let (mut hand, mut manual) = (Vec::new(), false);
        let mut zones = Vec::new();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            let unit = |old: f32| v.parse::<f32>().ok().filter(|f| f.is_finite()).map_or(old, |f| f.clamp(0.0, 1.0));
            let list = || v.split(',').filter_map(|p| p.trim().parse::<f32>().ok()).collect::<Vec<_>>();
            match k {
                "on" => c.on = v == "1",
                "mode" => {
                    c.mode = match v {
                        "color" => Mode::Color,
                        "flow" => Mode::Flow,
                        _ => Mode::Screen,
                    }
                }
                "bright" => c.bright = unit(c.bright),
                "smooth" => c.smooth = unit(c.smooth),
                "vivid" => c.vivid = unit(c.vivid),
                "hue" => c.hue = unit(c.hue),
                "sat" => c.sat = unit(c.sat),
                "speed" => c.speed = unit(c.speed),
                "spread" => c.spread = unit(c.spread),
                "temp" => c.temp = unit(c.temp),
                "skip_bars" => c.skip_bars = v == "1",
                "port" => c.port = v.into(),
                "baud" => c.baud = v.parse().ok().filter(|b| *b >= 9600).unwrap_or(c.baud),
                "order" => c.order = ORDERS.iter().position(|o| *o == v).unwrap_or(0),
                "monitor" => c.monitor = v.parse().unwrap_or(0),
                "monitor_id" => c.monitor_id = v.into(),
                "gamma" => c.gamma = v.parse::<f32>().ok().filter(|g| (1.0..=4.0).contains(g)).unwrap_or(c.gamma),
                "balance" => {
                    if let [r, g, b] = list()[..] {
                        c.balance = [r, g, b].map(|f| f.clamp(0.0, 1.0));
                    }
                }
                "told" => c.told = v.into(),
                "leds" => count = v.parse().unwrap_or(count),
                "pitch_mm" => pitch = v.parse().unwrap_or(pitch),
                "screen_mm" => {
                    if let [w, h] = list()[..] {
                        size = (w, h);
                    }
                }
                "strip_mm" => {
                    if let [w, h] = list()[..] {
                        strip = Some((w, h));
                    }
                }
                "reach" => {
                    if let [x, y] = list()[..] {
                        reach = Some((x, y));
                    }
                }
                "first" => first = v.parse().unwrap_or(0),
                "clockwise" => cw = v == "1",
                "layout" => lit = v.bytes().map(|b| b == b'1').collect(),
                "manual" => manual = v == "1",
                "hand" => hand = list().as_chunks::<2>().0.iter().map(|p| Led { at: p[0], depth: p[1] }).collect(),
                // Eski sürümün kaydı; yerleşime çevrilir.
                "zone" => {
                    if let [x, y, w, h] = list()[..] {
                        zones.push(Zone { x, y, w, h });
                    }
                }
                _ => {}
            }
        }
        let known = !lit.is_empty();
        if known {
            let mut l = Layout::restore(count, pitch, strip.unwrap_or(size), lit, first, cw);
            if size.0 >= 50.0 && size.1 >= 50.0 {
                l.screen = size;
            }
            if let Some(r) = reach {
                l.set_reach(r);
            }
            l.restore_hand(hand, manual);
            c.set_layout(l);
        } else if !zones.is_empty() {
            c.zones = zones;
        }
        (c, known)
    }

    fn text(&self) -> String {
        let mode = match self.mode {
            Mode::Screen => "screen",
            Mode::Color => "color",
            Mode::Flow => "flow",
        };
        let [r, g, b] = self.balance;
        let mut s = format!(
            "on={}\nmode={mode}\nbright={}\nsmooth={}\nvivid={}\nhue={}\nsat={}\nspeed={}\nspread={}\ntemp={}\n\
             skip_bars={}\nport={}\nbaud={}\norder={}\nmonitor={}\nmonitor_id={}\ngamma={}\nbalance={r},{g},{b}\ntold={}\n",
            self.on as u8, self.bright, self.smooth, self.vivid, self.hue, self.sat, self.speed, self.spread,
            self.temp, self.skip_bars as u8, self.port, self.baud, ORDERS[self.order], self.monitor,
            self.monitor_id, self.gamma, self.told,
        );
        let l = &self.layout;
        s += &format!(
            "leds={}\npitch_mm={}\nscreen_mm={},{}\nstrip_mm={},{}\nreach={},{}\nfirst={}\nclockwise={}\nlayout=",
            l.count, l.pitch, l.screen.0, l.screen.1, l.size.0, l.size.1, l.reach.0, l.reach.1, l.start, l.cw as u8
        );
        s.extend(l.lit.iter().map(|b| if *b { '1' } else { '0' }));
        // Elle dizilim: LED başına çevredeki yeri ve kenardan içeri uzaklığı, mm.
        s += &format!("\nmanual={}\nhand=", l.manual as u8);
        let hand: Vec<_> = l.hand.iter().map(|h| format!("{},{}", h.at, h.depth)).collect();
        s + &hand.join(",") + "\n"
    }

    pub fn save(&self) {
        // Yarım yazılmış dosya kalmasın: önce yanına yaz, sonra yerine koy.
        let tmp = path().with_extension("tmp");
        if std::fs::write(&tmp, self.text()).is_ok() {
            let _ = std::fs::rename(&tmp, path());
        }
    }
}

type Sections = HashMap<String, HashMap<String, String>>;

fn sections(text: &str) -> Sections {
    let mut out = Sections::new();
    let mut cur = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            cur = name.into();
        } else if let Some((k, v)) = line.split_once('=') {
            out.entry(cur.clone()).or_default().insert(k.into(), v.into());
        }
    }
    out
}

fn get<'a>(s: &'a Sections, sec: &str, key: &str) -> Option<&'a str> {
    s.get(sec)?.get(key).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut c = Config {
            mode: Mode::Flow,
            order: 2,
            hue: 0.25,
            balance: [1.0, 0.97, 0.99],
            told: "1.2.3".into(),
            monitor: 1,
            monitor_id: r"\\?\DISPLAY#ABC1234#5&1a2b3c&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
            ..Default::default()
        };
        let mut l = Layout::new(90, 1000.0 / 74.0, (597.0, 336.0));
        l.flip();
        l.take(l.start);
        c.set_layout(l.clone());
        assert_eq!(Config::parse(&c.text()), (c.clone(), true));
        l.screen = (620.0, 350.0);
        l.set_reach((0.31, 0.08));
        l.set_manual(true);
        l.move_led(7, Led { at: 123.4, depth: 56.7 }, false, 0.0);
        c.set_layout(l);
        assert_eq!(Config::parse(&c.text()), (c, true));
    }

    #[test]
    fn prismatik_import() {
        let main = sections("[Adalight]\nSerialPort=COM7\nNumberOfLeds=1\nColorSequence=GRB\n");
        let prof = sections("[LED_1]\nPosition=@Point(2880 540)\nSize=@Size(192 108)\nCoefGreen=0.97\n");
        let mut c = Config::default();
        c.import(&main, &prof, &[[0.0, 0.0, 1920.0, 1080.0], [1920.0, 0.0, 1920.0, 1080.0]]);
        assert_eq!((c.port.as_str(), c.order, c.monitor), ("COM7", 2, 1));
        assert_eq!(c.zones, [Zone { x: 0.5, y: 0.5, w: 0.1, h: 0.1 }]);
        assert_eq!(c.balance, [1.0, 0.97, 1.0]);
    }
}
