//! Adalight protokolü ile seri port çıkışı.

use windows::core::{Error, Result, HSTRING};
use windows::Win32::Devices::Communication::*;
use windows::Win32::Foundation::{CloseHandle, ERROR_TIMEOUT, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::*;

pub struct Serial(HANDLE);

impl Serial {
    pub fn open(port: &str, baud: u32) -> Result<Serial> {
        unsafe {
            let h = CreateFileW(
                &HSTRING::from(format!(r"\\.\{port}")),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )?;
            let s = Serial(h);
            let mut dcb = DCB { DCBlength: size_of::<DCB>() as u32, ..Default::default() };
            GetCommState(h, &mut dcb)?;
            dcb.BaudRate = baud;
            dcb.ByteSize = 8;
            dcb.Parity = NOPARITY;
            dcb.StopBits = ONESTOPBIT;
            dcb._bitfield = 0x1011; // ikili kip, DTR ve RTS açık, akış denetimi yok
            SetCommState(h, &dcb)?;
            SetCommTimeouts(h, &COMMTIMEOUTS { WriteTotalTimeoutConstant: 300, ..Default::default() })?;
            Ok(s)
        }
    }

    pub fn send(&self, packet: &[u8]) -> Result<()> {
        let mut n = 0;
        unsafe { WriteFile(self.0, Some(packet), Some(&mut n), None)? };
        if n as usize == packet.len() {
            Ok(())
        } else {
            Err(Error::from(ERROR_TIMEOUT))
        }
    }
}

impl Drop for Serial {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn packet(leds: &[[u8; 3]], order: &str) -> Vec<u8> {
    let n = leds.len().saturating_sub(1) as u16;
    let [hi, lo] = n.to_be_bytes();
    let mut p = vec![b'A', b'd', b'a', hi, lo, hi ^ lo ^ 0x55];
    for led in leds {
        p.extend(order.bytes().map(|c| led["RGB".bytes().position(|k| k == c).unwrap_or(0)]));
    }
    p
}

/// Bilgisayardaki seri portlar, numara sırasıyla.
pub fn ports() -> Vec<String> {
    let mut buf = vec![0u16; 65536];
    let n = unsafe { QueryDosDeviceW(None, Some(&mut buf)) } as usize;
    let mut list: Vec<u32> = String::from_utf16_lossy(&buf[..n])
        .split('\0')
        .filter_map(|s| s.strip_prefix("COM")?.parse().ok())
        .collect();
    list.sort();
    list.into_iter().map(|n| format!("COM{n}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adalight_packet() {
        let p = packet(&[[1, 2, 3]; 60], "GRB");
        assert_eq!(p[..9], [b'A', b'd', b'a', 0, 59, 59 ^ 0x55, 2, 1, 3]);
        assert_eq!(p.len(), 186);
    }
}
