// Bound directory allocations before the ZIP reader constructs its index.
use super::*;
use std::io::{Read, Seek, SeekFrom};

const MAX_DIRECTORY: u64 = 64 * 1024 * 1024;
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
fn u32_at(b: &[u8], i: usize) -> u64 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as u64
}
fn u16_at(b: &[u8], i: usize) -> u64 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as u64
}

pub fn open(path: &Path) -> Result<ZipArchive<File>> {
    let mut f = File::open(path)?;
    let length = f.metadata()?.len();
    ensure!(length >= 22, "Missing ZIP directory");
    let start = length.saturating_sub(65535 + 22 + 20 + 56);
    f.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0; (length - start) as usize];
    f.read_exact(&mut tail)?;
    let pos = tail[..tail.len() - 18]
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .context("Missing ZIP footer")?;
    let footer = &tail[pos..];
    ensure!(
        u16_at(footer, 20) + 22 == footer.len() as u64,
        "Unexpected ZIP footer length"
    );
    let (count, size) = if pos >= 20 && &tail[pos - 20..pos - 16] == b"PK\x06\x07" {
        ensure!(
            pos >= 76 && u64_at(&tail, pos - 16) == start + pos as u64 - 76,
            "Unsupported ZIP64 layout"
        );
        let ext = &tail[pos - 76..pos - 20];
        ensure!(
            &ext[..4] == b"PK\x06\x06" && u64_at(ext, 4) == 44,
            "Unsupported ZIP64 directory"
        );
        ensure!(
            u64_at(ext, 48).checked_add(u64_at(ext, 40)) == Some(start + pos as u64 - 76),
            "ZIP64 directory mismatch"
        );
        (u64_at(ext, 32), u64_at(ext, 40))
    } else {
        ensure!(
            u16_at(footer, 8) == u16_at(footer, 10),
            "Split archives are unsupported"
        );
        (u16_at(footer, 8), u32_at(footer, 12))
    };
    ensure!(
        count <= MAX_ITEMS as u64 && size <= MAX_DIRECTORY,
        "ZIP directory exceeds safety limits"
    );
    let z = ZipArchive::new(f)?;
    ensure!(z.len() as u64 == count, "Inconsistent ZIP directory");
    Ok(z)
}
