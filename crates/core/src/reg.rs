//! Small HKCU/HKLM helpers, always on the 64-bit registry view.
//! Values move in and out as [`RegData`], which is also what the journal stores.

use crate::journal::RegData;
use crate::util::wide;
use anyhow::{anyhow, bail, Result};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    pub fn parse(s: &str) -> Result<Hive> {
        match s.to_ascii_uppercase().as_str() {
            "HKCU" | "HKEY_CURRENT_USER" => Ok(Hive::CurrentUser),
            "HKLM" | "HKEY_LOCAL_MACHINE" => Ok(Hive::LocalMachine),
            _ => bail!("unknown registry hive {s}"),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self { Hive::CurrentUser => "HKCU", Hive::LocalMachine => "HKLM" }
    }
    fn root(self) -> HKEY {
        match self { Hive::CurrentUser => HKEY_CURRENT_USER, Hive::LocalMachine => HKEY_LOCAL_MACHINE }
    }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn err(code: u32, what: &str, hive: Hive, key: &str) -> anyhow::Error {
    if code == ERROR_ACCESS_DENIED {
        anyhow!("access denied {what} {}\\{key} (needs administrator)", hive.as_str())
    } else {
        anyhow!("registry error {code} {what} {}\\{key}", hive.as_str())
    }
}

fn open(hive: Hive, key: &str, access: u32) -> Result<Option<Key>> {
    let mut hk: HKEY = std::ptr::null_mut();
    let k = wide(key);
    let rc = unsafe { RegOpenKeyExW(hive.root(), k.as_ptr(), 0, access | KEY_WOW64_64KEY, &mut hk) };
    match rc {
        ERROR_SUCCESS => Ok(Some(Key(hk))),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        c => Err(err(c, "opening", hive, key)),
    }
}

fn create(hive: Hive, key: &str) -> Result<Key> {
    let mut hk: HKEY = std::ptr::null_mut();
    let k = wide(key);
    let rc = unsafe {
        RegCreateKeyExW(
            hive.root(),
            k.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            std::ptr::null(),
            &mut hk,
            std::ptr::null_mut(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(err(rc, "creating", hive, key));
    }
    Ok(Key(hk))
}

pub fn key_exists(hive: Hive, key: &str) -> Result<bool> {
    Ok(open(hive, key, KEY_READ)?.is_some())
}

/// Read a value. `Ok(None)` when the key or value does not exist.
pub fn read(hive: Hive, key: &str, name: &str) -> Result<Option<RegData>> {
    let Some(hk) = open(hive, key, KEY_QUERY_VALUE)? else { return Ok(None) };
    let n = wide(name);
    let mut ty = 0u32;
    let mut size = 0u32;
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let rc = unsafe {
            RegQueryValueExW(hk.0, n.as_ptr(), std::ptr::null(), &mut ty, if buf.is_empty() { std::ptr::null_mut() } else { buf.as_mut_ptr() }, &mut size)
        };
        match rc {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            ERROR_SUCCESS if !buf.is_empty() || size == 0 => break,
            ERROR_SUCCESS | ERROR_MORE_DATA => buf.resize(size.max(1) as usize, 0),
            c => return Err(err(c, "reading", hive, key)),
        }
    }
    buf.truncate(size as usize);
    Ok(Some(decode(ty, buf)))
}

fn utf16_string(bytes: &[u8]) -> String {
    let w: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

fn decode(ty: u32, buf: Vec<u8>) -> RegData {
    match ty {
        REG_DWORD if buf.len() >= 4 => RegData::Dword(u32::from_le_bytes(buf[..4].try_into().unwrap())),
        REG_QWORD if buf.len() >= 8 => RegData::Qword(u64::from_le_bytes(buf[..8].try_into().unwrap())),
        REG_SZ => RegData::Sz(utf16_string(&buf)),
        REG_EXPAND_SZ => RegData::ExpandSz(utf16_string(&buf)),
        REG_BINARY => RegData::Binary(buf),
        kind => RegData::Other { kind, data: buf },
    }
}

fn encode(d: &RegData) -> (u32, Vec<u8>) {
    fn sz(s: &str) -> Vec<u8> {
        s.encode_utf16().chain(std::iter::once(0)).flat_map(|c| c.to_le_bytes()).collect()
    }
    match d {
        RegData::Dword(v) => (REG_DWORD, v.to_le_bytes().to_vec()),
        RegData::Qword(v) => (REG_QWORD, v.to_le_bytes().to_vec()),
        RegData::Sz(s) => (REG_SZ, sz(s)),
        RegData::ExpandSz(s) => (REG_EXPAND_SZ, sz(s)),
        RegData::Binary(b) => (REG_BINARY, b.clone()),
        RegData::Other { kind, data } => (*kind, data.clone()),
    }
}

/// Write a value, creating the key if needed.
pub fn write(hive: Hive, key: &str, name: &str, data: &RegData) -> Result<()> {
    let hk = create(hive, key)?;
    let n = wide(name);
    let (ty, bytes) = encode(data);
    let rc = unsafe { RegSetValueExW(hk.0, n.as_ptr(), 0, ty, bytes.as_ptr(), bytes.len() as u32) };
    if rc != ERROR_SUCCESS {
        return Err(err(rc, "writing", hive, key));
    }
    Ok(())
}

/// Delete a value. Missing key/value is fine.
pub fn delete_value(hive: Hive, key: &str, name: &str) -> Result<()> {
    let Some(hk) = open(hive, key, KEY_SET_VALUE)? else { return Ok(()) };
    let n = wide(name);
    match unsafe { RegDeleteValueW(hk.0, n.as_ptr()) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        c => Err(err(c, "deleting a value in", hive, key)),
    }
}

/// Put a journaled value back: `Some` is written, `None` (did not exist) is deleted.
pub fn restore(hive: Hive, key: &str, name: &str, original: Option<&RegData>) -> Result<()> {
    match original {
        Some(d) => write(hive, key, name, d),
        None => delete_value(hive, key, name),
    }
}

/// Delete a key only if it has no values and no subkeys. Returns true if deleted.
pub fn delete_key_if_empty(hive: Hive, key: &str) -> Result<bool> {
    let Some(hk) = open(hive, key, KEY_READ)? else { return Ok(false) };
    let (mut subkeys, mut values) = (0u32, 0u32);
    let rc = unsafe {
        RegQueryInfoKeyW(
            hk.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null(), &mut subkeys, std::ptr::null_mut(),
            std::ptr::null_mut(), &mut values, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(),
        )
    };
    drop(hk);
    if rc != ERROR_SUCCESS {
        return Err(err(rc, "inspecting", hive, key));
    }
    if subkeys != 0 || values != 0 {
        return Ok(false);
    }
    let k = wide(key);
    match unsafe { RegDeleteKeyExW(hive.root(), k.as_ptr(), KEY_WOW64_64KEY, 0) } {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        c => Err(err(c, "deleting", hive, key)),
    }
}

/// Delete a key and everything under it (used by tests to clean up their scratch key).
pub fn delete_tree(hive: Hive, key: &str) -> Result<()> {
    let k = wide(key);
    match unsafe { RegDeleteTreeW(hive.root(), k.as_ptr()) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => {}
        c => return Err(err(c, "deleting tree", hive, key)),
    }
    match unsafe { RegDeleteKeyExW(hive.root(), k.as_ptr(), KEY_WOW64_64KEY, 0) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        c => Err(err(c, "deleting", hive, key)),
    }
}

/// The keys from `key` upward that do not exist yet, outermost first.
pub fn missing_keys(hive: Hive, key: &str) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    let mut cur = key.trim_end_matches('\\').to_string();
    while !cur.is_empty() && !key_exists(hive, &cur)? {
        missing.push(cur.clone());
        match cur.rfind('\\') {
            Some(i) => cur.truncate(i),
            None => break,
        }
    }
    missing.reverse();
    Ok(missing)
}

pub fn read_dword(hive: Hive, key: &str, name: &str) -> Result<Option<u32>> {
    Ok(match read(hive, key, name)? {
        Some(RegData::Dword(v)) => Some(v),
        Some(RegData::Qword(v)) => Some(v as u32),
        _ => None,
    })
}

pub fn read_string(hive: Hive, key: &str, name: &str) -> Result<Option<String>> {
    Ok(match read(hive, key, name)? {
        Some(RegData::Sz(s)) | Some(RegData::ExpandSz(s)) => Some(s),
        _ => None,
    })
}


/// Names of the direct subkeys of `key` (empty when the key does not exist).
pub fn subkeys(hive: Hive, key: &str) -> Result<Vec<String>> {
    let Some(k) = open(hive, key, KEY_READ)? else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    let mut i = 0u32;
    loop {
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(k.0, i, buf.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        if rc != ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
        i += 1;
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A unique scratch key under HKCU\Software\SenseiDE-test, deleted on drop.
    pub(crate) struct TestKey(pub String);
    impl TestKey {
        pub fn new(tag: &str) -> TestKey {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            TestKey(format!(r"Software\SenseiDE-test\{}-{}-{}", tag, std::process::id(), n))
        }
    }
    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = delete_tree(Hive::CurrentUser, &self.0);
            let _ = delete_key_if_empty(Hive::CurrentUser, r"Software\SenseiDE-test");
        }
    }

    #[test]
    fn read_write_delete_all_types() {
        let k = TestKey::new("reg");
        let h = Hive::CurrentUser;
        assert_eq!(read(h, &k.0, "x").unwrap(), None);
        for (name, d) in [
            ("d", RegData::Dword(0xdead_beef)),
            ("q", RegData::Qword(u64::MAX - 5)),
            ("s", RegData::Sz("~ HIGHDPIAWARE é".into())),
            ("e", RegData::ExpandSz("%TEMP%\\x".into())),
            ("b", RegData::Binary(vec![1, 2, 3, 0, 255])),
            ("empty", RegData::Sz(String::new())),
        ] {
            write(h, &k.0, name, &d).unwrap();
            assert_eq!(read(h, &k.0, name).unwrap(), Some(d));
        }
        delete_value(h, &k.0, "d").unwrap();
        delete_value(h, &k.0, "d").unwrap();
        assert_eq!(read(h, &k.0, "d").unwrap(), None);
        assert!(!delete_key_if_empty(h, &k.0).unwrap());
        let sub = format!(r"{}\a\b", k.0);
        assert_eq!(missing_keys(h, &sub).unwrap(), vec![format!(r"{}\a", k.0), sub.clone()]);
        write(h, &sub, "v", &RegData::Dword(1)).unwrap();
        delete_value(h, &sub, "v").unwrap();
        assert!(delete_key_if_empty(h, &sub).unwrap());
        assert!(key_exists(h, &format!(r"{}\a", k.0)).unwrap());
    }
}
