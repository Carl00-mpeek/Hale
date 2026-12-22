//! Ekran yakalama: DXGI Desktop Duplication. Küçültmeyi GPU yapar (mipmap),
//! işlemciye yalnızca ~240×135'lik görüntü iner.

use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY};

use crate::config::Zone;
use crate::layout::edid_size;

/// Bağlı ekranlar ve masaüstündeki yerleri; birincil ekran başta.
pub fn outputs() -> Vec<(IDXGIAdapter1, IDXGIOutput, [f32; 4])> {
    let mut list = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return list };
        for a in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(output) = adapter.EnumOutputs(o) else { break };
                let Ok(d) = output.GetDesc() else { continue };
                let r = d.DesktopCoordinates;
                let rect = [r.left, r.top, r.right - r.left, r.bottom - r.top].map(|v| v as f32);
                list.push((adapter.clone(), output, rect));
            }
        }
    }
    list.sort_by_key(|(_, _, r)| (r[0] != 0.0 || r[1] != 0.0, r[0] as i32, r[1] as i32));
    list
}

/// Seçilebilen ekran.
pub struct Screen {
    /// Windows'taki kimliği; ekranların sırası değişse de aynı kalır. Okunamazsa boş.
    pub id: String,
    /// Masaüstündeki yeri: x, y, genişlik, yükseklik.
    pub rect: [f32; 4],
}

/// `outputs` ile aynı sırada.
pub fn screens() -> Vec<Screen> {
    let list = outputs();
    list.iter().map(|(_, o, r)| Screen { id: device_id(o).unwrap_or_default(), rect: *r }).collect()
}

/// Kayıtlı ekranın bugünkü sırası. Kimliği bulunamazsa kayıtlı sıra, o da yoksa ilk ekran.
pub fn pick<'a>(ids: impl ExactSizeIterator<Item = &'a str>, id: &str, index: usize) -> usize {
    let fallback = if index < ids.len() { index } else { 0 };
    let mut ids = ids;
    ids.position(|i| !id.is_empty() && i == id).unwrap_or(fallback)
}

/// Ekranın kullanıcının gördüğü yerine göre adı; yerleri karışıksa sıra numarası.
pub fn place_name(rects: &[[f32; 4]], i: usize) -> String {
    let number = format!("{} / {}", i + 1, rects.len());
    let Some(me) = rects.get(i) else { return number };
    // Bir eksende hiç çakışmıyorlarsa o eksendeki sıra adı verir.
    for (axis, names) in [(0, ["Sol", "Orta", "Sağ"]), (1, ["Üst", "Orta", "Alt"])] {
        let apart = |a: &[f32; 4], b: &[f32; 4]| a[axis] + a[axis + 2] <= b[axis] || b[axis] + b[axis + 2] <= a[axis];
        if !rects.iter().enumerate().all(|(k, a)| rects[k + 1..].iter().all(|b| apart(a, b))) {
            continue;
        }
        let before = rects.iter().filter(|r| r[axis] < me[axis]).count();
        match rects.len() {
            2 => return names[before * 2].into(),
            3 => return names[before].into(),
            _ => {}
        }
    }
    number
}

/// Monitörün görüntü alanı, mm. EDID yoksa ya da saçmaysa 24 inç varsayılır.
pub fn size_mm(monitor: usize) -> (f32, f32) {
    let list = outputs();
    let Some((_, output, r)) = list.get(monitor).or(list.first()) else { return (531.0, 299.0) };
    let aspect = r[2] / r[3].max(1.0);
    let of = |diag: f32| {
        let h = diag / (1.0 + aspect * aspect).sqrt();
        ((h * aspect).round(), h.round())
    };
    let Some((w, h)) = read_edid(output).and_then(|e| edid_size(&e)) else { return of(609.6) };
    let (w, h) = if (aspect < 1.0) == (w < h) { (w, h) } else { (h, w) }; // dik duran ekran
    if (w / h / aspect - 1.0).abs() < 0.08 {
        (w, h)
    } else {
        of(w.hypot(h))
    }
}

/// `\\?\DISPLAY#model#örnek#{...}`
fn device_id(output: &IDXGIOutput) -> Option<String> {
    unsafe {
        let name = output.GetDesc().ok()?.DeviceName;
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        const INTERFACE_NAME: u32 = 1;
        EnumDisplayDevicesW(PCWSTR(name.as_ptr()), 0, &mut d, INTERFACE_NAME).ok().ok()?;
        let len = d.DeviceID.iter().position(|c| *c == 0).unwrap_or(d.DeviceID.len());
        Some(String::from_utf16_lossy(&d.DeviceID[..len]))
    }
}

fn read_edid(output: &IDXGIOutput) -> Option<Vec<u8>> {
    unsafe {
        let id = device_id(output)?;
        let mut parts = id.split('#').skip(1);
        let (model, instance) = (parts.next()?, parts.next()?);
        let key = HSTRING::from(format!(
            r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{instance}\Device Parameters"
        ));
        let mut buf = vec![0u8; 1024];
        let mut len = buf.len() as u32;
        let out = Some(buf.as_mut_ptr().cast());
        RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("EDID"), RRF_RT_REG_BINARY, None, out, Some(&mut len)).ok().ok()?;
        buf.truncate(len as usize);
        Some(buf)
    }
}

struct Textures {
    mips: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
    level: u32,
}

pub struct Capture {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dupl: IDXGIOutputDuplication,
    tex: Option<Textures>,
    pub w: usize,
    pub h: usize,
    /// BGRA, `w * h * 4`. İlk kare gelene kadar boş.
    pub pixels: Vec<u8>,
}

impl Capture {
    pub fn new(monitor: usize, id: &str) -> Result<Capture> {
        let list = outputs();
        let ids: Vec<_> = list.iter().map(|(_, o, _)| device_id(o).unwrap_or_default()).collect();
        let (adapter, output, _) = list.get(pick(ids.iter().map(String::as_str), id, monitor)).ok_or(E_FAIL)?;
        let (mut device, mut ctx) = (None, None);
        unsafe {
            D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )?;
            let (device, ctx) = (device.ok_or(E_FAIL)?, ctx.ok_or(E_FAIL)?);
            let dupl = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
            Ok(Capture { device, ctx, dupl, tex: None, w: 0, h: 0, pixels: Vec::new() })
        }
    }

    /// Yeni kare varsa `pixels`i günceller. Hata: yakalama yeniden kurulmalı.
    pub fn grab(&mut self) -> Result<()> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            match self.dupl.AcquireNextFrame(0, &mut info, &mut res) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
                r => r?,
            }
            // Yalnızca fare oynadıysa görüntü aynıdır.
            let done = if info.LastPresentTime != 0 || self.pixels.is_empty() {
                res.ok_or(E_FAIL.into()).and_then(|r| self.shrink(&r.cast()?))
            } else {
                Ok(())
            };
            let _ = self.dupl.ReleaseFrame();
            done
        }
    }

    unsafe fn shrink(&mut self, frame: &ID3D11Texture2D) -> Result<()> {
        if self.tex.is_none() {
            self.tex = Some(self.textures(frame)?);
        }
        let t = self.tex.as_ref().unwrap();
        self.ctx.CopySubresourceRegion(&t.mips, 0, 0, 0, 0, frame, 0, None);
        self.ctx.GenerateMips(&t.view);
        self.ctx.CopySubresourceRegion(&t.staging, 0, 0, 0, 0, &t.mips, t.level, None);

        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        self.ctx.Map(&t.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        self.pixels.clear();
        for y in 0..self.h {
            let row = (map.pData as *const u8).add(y * map.RowPitch as usize);
            self.pixels.extend_from_slice(std::slice::from_raw_parts(row, self.w * 4));
        }
        self.ctx.Unmap(&t.staging, 0);
        Ok(())
    }

    unsafe fn textures(&mut self, frame: &ID3D11Texture2D) -> Result<Textures> {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        frame.GetDesc(&mut d);
        let mut level = 0;
        while d.Width >> level > 320 {
            level += 1;
        }
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: d.Width,
            Height: d.Height,
            MipLevels: level + 1,
            ArraySize: 1,
            Format: d.Format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let (mut mips, mut view, mut staging) = (None, None, None);
        self.device.CreateTexture2D(&desc, None, Some(&mut mips))?;
        let mips = mips.ok_or(E_FAIL)?;
        self.device.CreateShaderResourceView(&mips, None, Some(&mut view))?;

        desc.Width = (d.Width >> level).max(1);
        desc.Height = (d.Height >> level).max(1);
        desc.MipLevels = 1;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        self.device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        (self.w, self.h) = (desc.Width as usize, desc.Height as usize);
        Ok(Textures { mips, view: view.ok_or(E_FAIL)?, staging: staging.ok_or(E_FAIL)?, level })
    }
}

/// Bölgenin ortalama rengi (RGB, 0..1). `bar`: üst/alt siyah bandın kesri.
pub fn average(px: &[u8], w: usize, h: usize, z: &Zone, bar: f32) -> [f32; 3] {
    let span = |a: f32, b: f32, n: usize| {
        let lo = ((a * n as f32).round().max(0.0) as usize).min(n - 1);
        let hi = ((b * n as f32).round().max(0.0) as usize).clamp(lo + 1, n);
        lo..hi
    };
    let fit = |y: f32| bar + y.clamp(0.0, 1.0) * (1.0 - 2.0 * bar);
    let cols = span(z.x, z.x + z.w, w);
    let mut sum = [0u32; 3];
    let mut n = 0;
    for y in span(fit(z.y), fit(z.y + z.h), h) {
        for p in px[(y * w + cols.start) * 4..(y * w + cols.end) * 4].as_chunks::<4>().0 {
            for c in 0..3 {
                sum[c] += p[2 - c] as u32;
            }
            n += 1;
        }
    }
    sum.map(|s| s as f32 / (n as f32 * 255.0))
}

/// Filmlerdeki üst/alt siyah bantları izler; ani değişimlere atlamaz.
#[derive(Default)]
pub struct Bars {
    rows: usize,
    candidate: usize,
    held: u32,
}

impl Bars {
    pub fn update(&mut self, px: &[u8], w: usize, h: usize) -> f32 {
        let dark = |y: usize| px[y * w * 4..(y + 1) * w * 4].as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|v| *v <= 10));
        let limit = h / 4;
        let top = (0..limit).take_while(|y| dark(*y)).count();
        let bottom = (0..limit).take_while(|y| dark(h - 1 - *y)).count();
        // Karanlık sahne ya da alt banttaki altyazı: kararı değiştirme.
        let seen = if top == limit || (top.abs_diff(bottom) > 2 && top >= self.rows) { self.rows } else { top };
        if seen == self.candidate {
            self.held += 1;
        } else {
            (self.candidate, self.held) = (seen, 0);
        }
        let wait = if seen > self.rows { 50 } else { 8 };
        if self.held >= wait {
            self.rows = seen;
        }
        self.rows as f32 / h as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Üst ve alt 4 satırı siyah, ortası düz kırmızı 40×40 görüntü.
    fn letterbox() -> Vec<u8> {
        (0..40).flat_map(|y| [0, 0, if (4..36).contains(&y) { 255 } else { 0 }, 255].repeat(40)).collect()
    }

    #[test]
    fn picked_screen_survives_reordering() {
        let pick = |ids: &[&str], id, index| pick(ids.iter().copied(), id, index);
        assert_eq!(pick(&["a", "b"], "b", 1), 1);
        assert_eq!(pick(&["b", "a"], "b", 1), 0);
        assert_eq!(pick(&["a", "c"], "b", 1), 1); // takılı değil: eski sıra
        assert_eq!(pick(&["a"], "b", 1), 0);
        assert_eq!(pick(&["", ""], "", 1), 1); // eski kayıt
        assert_eq!(pick(&[], "b", 1), 0);
    }

    #[test]
    fn screens_are_named_by_place() {
        let at = |x: f32, y: f32| [x, y, 1920.0, 1080.0];
        let names = |r: &[[f32; 4]]| (0..r.len()).map(|i| place_name(r, i)).collect::<Vec<_>>();
        assert_eq!(names(&[at(0.0, 0.0), at(1920.0, 200.0)]), ["Sol", "Sağ"]);
        assert_eq!(names(&[at(0.0, 0.0), at(-1920.0, 0.0)]), ["Sağ", "Sol"]);
        assert_eq!(names(&[at(0.0, 0.0), at(300.0, -1080.0)]), ["Alt", "Üst"]);
        assert_eq!(names(&[at(0.0, 0.0), at(-1920.0, 0.0), at(1920.0, 0.0)]), ["Orta", "Sol", "Sağ"]);
        assert_eq!(names(&[at(0.0, 0.0), at(1920.0, 0.0), at(0.0, 1080.0)]), ["1 / 3", "2 / 3", "3 / 3"]);
        assert_eq!(names(&[at(0.0, 0.0)]), ["1 / 1"]);
    }

    #[test]
    fn bars_are_skipped() {
        let px = letterbox();
        let mut bars = Bars::default();
        let bar = (0..60).map(|_| bars.update(&px, 40, 40)).last().unwrap();
        assert_eq!(bar, 0.1);
        let z = Zone { x: 0.4, y: -0.01, w: 0.1, h: 0.1 };
        assert_eq!(average(&px, 40, 40, &z, bar), [1.0, 0.0, 0.0]);
        assert_eq!(average(&px, 40, 40, &z, 0.0), [0.0; 3]);
    }

    #[test]
    fn zones_outside_screen_do_not_panic() {
        let px = letterbox();
        for (x, y) in [(-2.0, -2.0), (3.0, 3.0), (0.99, 0.99)] {
            average(&px, 40, 40, &Zone { x, y, w: 0.1, h: 0.1 }, 0.0);
        }
    }
}
