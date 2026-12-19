//! Locate the installed package through Windows, then accept only the two
//! known, measured vector data payloads. Filenames, offsets or JS wrappers
//! alone are never enough to trust a resource.
use super::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
    Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily},
};

const PAYLOAD: [(&str, &str); 2] = [
    (
        "411645.",
        "f7d1e98fd23c510dc4b4708669366b485840d9fb667ca7ea7f039172598d672b",
    ),
    (
        "46532.",
        "55b89d48d15c4919fdb50cdd41caa0f3c092fa8c22567991e0fe1af3c04a64f4",
    ),
];
pub(super) fn resources() -> Vec<PathBuf> {
    codex_resources()
        .into_iter()
        .map(|path| path.join("webview.asar"))
        .filter(|path| path.is_file())
        .collect()
}

pub(crate) fn codex_resources() -> Vec<PathBuf> {
    let name = "OpenAI.Codex_2p2nqsd0c76g0"
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
    let (mut count, mut units) = (0, 0);
    // SAFETY: win32 returns the required lengths on the first call. All
    // name pointers on the second call are backed by 'names' for this loop.
    unsafe {
        if GetPackagesByPackageFamily(
            name.as_ptr(),
            &mut count,
            null_mut(),
            &mut units,
            null_mut(),
        ) != ERROR_INSUFFICIENT_BUFFER
            || !(1..=128).contains(&count)
            || !(1..=65536).contains(&units)
        {
            return vec![];
        }
        let mut slots = vec![null_mut(); count as usize];
        let mut names = vec![0u16; units as usize];
        if GetPackagesByPackageFamily(
            name.as_ptr(),
            &mut count,
            slots.as_mut_ptr(),
            &mut units,
            names.as_mut_ptr(),
        ) != ERROR_SUCCESS
        {
            return vec![];
        }
        let mut files = Vec::new();
        for package in slots.into_iter().take(count as usize) {
            if package.is_null() || !names.as_ptr_range().contains(&package.cast_const()) {
                continue;
            }
            let mut size = 0;
            if GetPackagePathByFullName(package, &mut size, null_mut()) != ERROR_INSUFFICIENT_BUFFER
                || !(2..=32768).contains(&size)
            {
                continue;
            }
            let mut path = vec![0u16; size as usize];
            if GetPackagePathByFullName(package, &mut size, path.as_mut_ptr()) != ERROR_SUCCESS {
                continue;
            }
            let Some(end) = path.iter().position(|&x| x == 0) else {
                continue;
            };
            files.push(PathBuf::from(OsString::from_wide(&path[..end])).join(r"app\resources"));
        }
        files
    }
}

fn at(file: &mut File, offset: u64, size: usize) -> Option<Vec<u8>> {
    if size > 12 * 1024 * 1024 || offset.checked_add(size as u64)? > file.metadata().ok()?.len() {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut data = vec![0; size];
    file.read_exact(&mut data).ok()?;
    Some(data)
}
fn payload(data: &[u8], index: usize) -> Option<Clip> {
    let text = std::str::from_utf8(data).ok()?;
    let json = text.split_once("JSON.parse('")?.1.split_once("')")?.0;
    if format!("{:x}", Sha256::digest(json.as_bytes())) != PAYLOAD.get(index)?.1 {
        return None;
    }
    Clip::parse(json)
}
fn header(file: &mut File) -> Option<(Value, u64)> {
    let bytes = at(file, 0, 16)?;
    let base = 8 + u32::from_le_bytes(bytes[4..8].try_into().ok()?) as u64;
    let len = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
    if !(17..=12 * 1024 * 1024).contains(&base) || base < 16 + len as u64 {
        return None;
    }
    let data = at(file, 16, len)?;
    Some((serde_json::from_slice(&data).ok()?, base))
}
fn from_index(file: &mut File, table: &Value, base: u64, i: usize) -> Option<Clip> {
    let dir = table
        .pointer("/files/webview/files/assets/files/async/files")?
        .as_object()?;
    let mut attempts = 0;
    for (name, obj) in dir {
        if !name.ends_with(".js") || obj.get("unpacked").is_some_and(|flag| flag == true) {
            continue;
        }
        if obj.pointer("/integrity/hash").and_then(Value::as_str) != Some(RECORDS[i].2)
            && !name.starts_with(PAYLOAD[i].0)
        {
            continue;
        }
        let Some(relative) = obj
            .get("offset")
            .and_then(Value::as_str)
            .and_then(|v| v.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(size) = obj
            .get("size")
            .and_then(Value::as_u64)
            .filter(|n| *n < 90_000)
        else {
            continue;
        };
        attempts += 1;
        if attempts > 4 {
            break;
        }
        if let Some(data) = at(file, base.checked_add(relative)?, size as usize)
            && let Some(digest) = obj.pointer("/integrity/hash").and_then(Value::as_str)
            && format!("{:x}", Sha256::digest(&data)) == digest
            && let Some(clip) = payload(&data, i)
        {
            return Some(clip);
        }
    }
    None
}
pub(super) fn load() -> [Option<Clip>; 2] {
    let mut found = [None, None];
    for path in resources() {
        let Ok(mut file) = File::open(path) else {
            continue;
        };
        for (i, (offset, size, hash)) in RECORDS.into_iter().enumerate() {
            if found[i].is_none()
                && let Some(bytes) = at(&mut file, offset, size)
                && format!("{:x}", Sha256::digest(&bytes)) == hash
            {
                found[i] = payload(&bytes, i)
            }
        }
        if found.iter().all(Option::is_some) {
            break;
        }
        let Some((index, base)) = header(&mut file) else {
            continue;
        };
        for (i, clip) in found.iter_mut().enumerate() {
            if clip.is_none() {
                *clip = from_index(&mut file, &index, base, i)
            }
        }
    }
    found
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_index_matches_known_payloads_and_rejects_unknown_bytes() {
        assert!(payload(b"JSON.parse('{}')", 0).is_none());
        assert!(payload(b"JSON.parse('test')", 1).is_none());
        let mut file = tempfile::tempfile().unwrap();
        assert!(at(&mut file, u64::MAX, 10).is_none());
        assert!(header(&mut file).is_none());
        if std::env::var_os("CHECK_LOCAL_MOTION").is_none() {
            return;
        }
        let paths = resources();
        assert!(!paths.is_empty());
        let mut file = File::open(&paths[0]).unwrap();
        let (table, base) = header(&mut file).unwrap();
        for i in 0..2 {
            let clip = from_index(&mut file, &table, base, i).expect("expected local motion data");
            assert_eq!(clip.frames, get(i).unwrap().frames);
            assert!(from_index(&mut file, &table, base + 1, i).is_none());
        }
    }
}
