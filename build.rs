//! Exe simgesini rc.exe gerektirmeden .res dosyası olarak üretir.

#[path = "src/icon.rs"]
mod icon;

/// Tek bir .res kaydı (tür ve ad sayısal).
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(v.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes()); // veri sürümü
    out.extend(0x1010u16.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // dil
    out.extend([0u8; 8]);
    out.extend(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[]);

    let sizes = [16usize, 24, 32, 48, 64];
    let mut group = Vec::new();
    let mut images = Vec::new();
    for v in [0u16, 1, sizes.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, &n) in sizes.iter().enumerate() {
        let mask = n.div_ceil(32) * 4 * n;
        let mut d = Vec::new();
        d.extend(40u32.to_le_bytes());
        d.extend((n as i32).to_le_bytes());
        d.extend((n as i32 * 2).to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(32u16.to_le_bytes());
        d.extend([0u8; 24]);
        for row in icon::pixels(n).chunks(n * 4).rev() {
            d.extend(row);
        }
        d.resize(d.len() + mask, 0);

        let id = i as u16 + 1;
        group.extend([n as u8, n as u8, 0, 0]);
        group.extend(1u16.to_le_bytes());
        group.extend(32u16.to_le_bytes());
        group.extend((d.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
        entry(&mut res, 3, id, &d);
        images.push(d);
    }
    entry(&mut res, 14, 1, &group);

    // Kurulum dosyasının simgesi: aynı başlık, sıra numarası yerine dosyadaki yer.
    let mut ico = group[..6].to_vec();
    let mut at = 6 + 16 * images.len();
    for (head, d) in group[6..].as_chunks::<14>().0.iter().zip(&images) {
        ico.extend(&head[..12]);
        ico.extend((at as u32).to_le_bytes());
        at += d.len();
    }
    ico.extend(images.concat());

    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(std::path::Path::new(&out).join("hale.ico"), ico).unwrap();
    let path = std::path::Path::new(&out).join("hale.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
