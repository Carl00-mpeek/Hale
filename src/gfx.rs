//! Direct2D + DirectComposition: saydam köşeli pencere ve birkaç çizim yardımcısı.

use std::mem::ManuallyDrop;

use windows::core::{w, Interface, Result, HSTRING};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

#[derive(Clone, Copy)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub fn rgb(c: [f32; 3]) -> Rgba {
        Rgba(c[0], c[1], c[2], 1.0)
    }
    pub fn a(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, self.3 * a)
    }
    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
    pub fn grow(self, d: f32) -> Rect {
        rect(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
    fn round(&self, r: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: r, radiusY: r }
    }
}

#[derive(Clone, Copy)]
pub enum Font {
    Title,
    Body,
    Small,
    Icon,
    Power,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    ctx: ID2D1DeviceContext,
    rt: ID2D1RenderTarget,
    swap: IDXGISwapChain1,
    brush: ID2D1SolidColorBrush,
    glow: ID2D1Bitmap,
    fonts: [IDWriteTextFormat; 5],
    _comp: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    /// Bölüm geçişlerinde tüm çizimlere uygulanan saydamlık.
    pub alpha: f32,
}

fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

const GLOW: usize = 96;

/// Işık lekesinin saydamlık maskesi: her LED için yeniden hesaplanmasın diye bir kez çizilir.
fn glow_mask() -> Vec<u8> {
    const CURVE: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.5), (0.7, 0.12), (1.0, 0.0)];
    let mid = GLOW as f32 / 2.0;
    (0..GLOW * GLOW)
        .map(|i| {
            let (x, y) = ((i % GLOW) as f32 + 0.5 - mid, (i / GLOW) as f32 + 0.5 - mid);
            let d = x.hypot(y) / (mid - 1.0);
            let v = CURVE.windows(2).find(|p| d < p[1].0).map_or(0.0, |p| {
                p[0].1 + (p[1].1 - p[0].1) * (d - p[0].0) / (p[1].0 - p[0].0)
            });
            (v * 255.0).round() as u8
        })
        .collect()
}

impl Gfx {
    pub fn new(hwnd: HWND, w: u32, h: u32, dpi: f32) -> Result<Gfx> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice1 = device.ok_or(E_FAIL)?.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForComposition(&dxgi, &desc, None)?;

            let comp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = comp.CreateTargetForHwnd(hwnd, true)?;
            let visual = comp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            comp.Commit()?;

            let ctx = D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let rt: ID2D1RenderTarget = ctx.cast()?;
            let brush = rt.CreateSolidColorBrush(&Rgba(1.0, 1.0, 1.0, 1.0).d2d(), None)?;

            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |name, weight, size| -> Result<IDWriteTextFormat> {
                let f = dw.CreateTextFormat(
                    name,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("tr-TR"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(f)
            };
            let (ui, icons) = (w!("Segoe UI"), w!("Segoe MDL2 Assets"));
            let fonts = [
                font(ui, DWRITE_FONT_WEIGHT_SEMI_BOLD, 16.0)?,
                font(ui, DWRITE_FONT_WEIGHT_NORMAL, 13.0)?,
                font(ui, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
                font(icons, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
                font(icons, DWRITE_FONT_WEIGHT_NORMAL, 22.0)?,
            ];
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let mask = glow_mask();
            let size = D2D_SIZE_U { width: GLOW as u32, height: GLOW as u32 };
            let glow = rt.CreateBitmap(size, Some(mask.as_ptr().cast()), GLOW as u32, &props)?;
            let g = Gfx { ctx, rt, swap, brush, glow, fonts, _comp: (comp, target, visual), alpha: 1.0 };
            g.attach(dpi)?;
            Ok(g)
        }
    }

    unsafe fn attach(&self, dpi: f32) -> Result<()> {
        let surface: IDXGISurface = self.swap.GetBuffer(0)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: ManuallyDrop::new(None),
        };
        let bmp = self.ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
        self.ctx.SetTarget(&bmp);
        self.ctx.SetDpi(dpi, dpi);
        Ok(())
    }

    pub fn resize(&self, w: u32, h: u32, dpi: f32) -> Result<()> {
        unsafe {
            self.ctx.SetTarget(None);
            self.swap.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            self.attach(dpi)
        }
    }

    pub fn begin(&self) {
        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
        }
    }

    pub fn end(&self) -> Result<()> {
        unsafe {
            self.ctx.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    fn paint(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.a(self.alpha).d2d()) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Rgba) {
        unsafe { self.rt.FillRoundedRectangle(&r.round(radius), self.paint(c)) }
    }

    pub fn stroke(&self, r: Rect, radius: f32, c: Rgba) {
        unsafe { self.rt.DrawRoundedRectangle(&r.grow(-0.5).round(radius - 0.5), self.paint(c), 1.0, None) }
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, c: Rgba) {
        let e = D2D1_ELLIPSE { point: pt(x, y), radiusX: r, radiusY: r };
        unsafe { self.rt.FillEllipse(&e, self.paint(c)) }
    }

    fn stops(&self, list: &[(f32, Rgba)]) -> Result<ID2D1GradientStopCollection> {
        let s: Vec<_> = list
            .iter()
            .map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: c.a(self.alpha).d2d() })
            .collect();
        unsafe { self.rt.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    /// Kenara doğru yumuşakça sönen ışık lekesi.
    pub fn glow(&self, x: f32, y: f32, r: f32, c: Rgba) {
        let dest = rect(x - r, y - r, 2.0 * r, 2.0 * r).d2d();
        unsafe {
            // Maskeyle doldurma yalnızca kenar yumuşatma kapalıyken çalışır.
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            self.rt.FillOpacityMask(
                &self.glow,
                self.paint(c),
                D2D1_OPACITY_MASK_CONTENT_GRAPHICS,
                Some(&dest),
                None,
            );
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn gradient(&self, r: Rect, radius: f32, list: &[(f32, Rgba)]) {
        let Ok(stops) = self.stops(list) else { return };
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(r.x, r.y), endPoint: pt(r.x + r.w, r.y) };
        unsafe {
            if let Ok(b) = self.rt.CreateLinearGradientBrush(&p, None, &stops) {
                self.rt.FillRoundedRectangle(&r.round(radius), &b);
            }
        }
    }

    pub fn text(&self, s: &str, r: Rect, font: Font, align: Align, c: Rgba) {
        let f = &self.fonts[font as usize];
        let a = match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        unsafe {
            let _ = f.SetTextAlignment(a);
            let s = HSTRING::from(s);
            self.rt.DrawText(
                s.as_wide(),
                f,
                &r.d2d(),
                self.paint(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}
