// Uygulama simgesi kodla çizilir: renkli bir hale. Hem build.rs (exe simgesi)
// hem uygulama (tepsi simgesi) bu dosyayı kullanır.

/// `n`×`n` piksel, yukarıdan aşağı, düz (premultiplied olmayan) BGRA.
pub fn pixels(n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * n * 4);
    let c = n as f32 / 2.0;
    let (ring, width) = (n as f32 * 0.36, n as f32 * 0.095);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = ((dx * dx + dy * dy).sqrt() - ring).abs();
            let a = (width - d + 0.5).clamp(0.0, 1.0);
            let hue = dy.atan2(dx) / std::f32::consts::TAU + 0.5;
            let ch = |shift: f32| {
                let v = 0.5 + 0.5 * ((hue + shift) * std::f32::consts::TAU).cos();
                ((0.25 + 0.75 * v) * 255.0) as u8
            };
            out.extend_from_slice(&[ch(0.33), ch(0.67), ch(0.0), (a * 255.0) as u8]);
        }
    }
    out
}
