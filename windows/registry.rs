//! The real registry of this PC.

use base64::{Engine, prelude::BASE64_STANDARD};
use gm_core::registry::{Peek, RegKey, RegKind, RegValue, Registry};
use std::borrow::Cow;
use std::io;
use winreg::enums::*;
use winreg::{HKEY, RegKey as Key, RegValue as Raw};

pub struct WindowsRegistry;

fn split(path: &str) -> io::Result<(HKEY, String)> {
    let path = path.replace('/', "\\");
    let (hive, sub) = path.split_once('\\').unwrap_or((&path, ""));
    let hive = match hive.to_uppercase().as_str() {
        "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        _ => return Err(io::Error::other("this part of the registry isn't used")),
    };
    if sub.is_empty() {
        return Err(io::Error::other("a whole part of the registry is never used"));
    }
    Ok((hive, sub.to_owned()))
}

fn open(path: &str) -> io::Result<Option<Key>> {
    let (hive, sub) = split(path)?;
    match Key::predef(hive).open_subkey_with_flags(sub, KEY_READ) {
        Ok(k) => Ok(Some(k)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

/// Turns a value into text that can be written back as the very same bytes, or `None` when that can't be done.
fn to_text(raw: &Raw) -> Option<(RegKind, String)> {
    let kind = match raw.vtype {
        REG_SZ => RegKind::String,
        REG_EXPAND_SZ => RegKind::ExpandString,
        REG_MULTI_SZ => RegKind::MultiString,
        REG_DWORD => RegKind::DWord,
        REG_QWORD => RegKind::QWord,
        REG_BINARY => RegKind::Binary,
        REG_NONE => RegKind::None,
        _ => return None,
    };
    let bytes = &raw.bytes[..];
    let text = match kind {
        RegKind::String | RegKind::ExpandString => String::from_utf16(&units(bytes)).ok()?.trim_end_matches('\0').to_owned(),
        RegKind::MultiString => {
            let all = String::from_utf16(&units(bytes)).ok()?;
            let all = all.strip_suffix('\0').unwrap_or(&all);
            all.strip_suffix('\0').unwrap_or(all).to_owned()
        }
        RegKind::DWord => u32::from_le_bytes(bytes.try_into().ok()?).to_string(),
        RegKind::QWord => u64::from_le_bytes(bytes.try_into().ok()?).to_string(),
        RegKind::Binary | RegKind::None => BASE64_STANDARD.encode(bytes),
    };
    Some((kind, text))
}

fn to_raw(value: &RegValue) -> io::Result<Raw<'static>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("the registry value \"{}\" in the backup can't be read", value.name));
    let wide = |text: &str, zeros: usize| text.encode_utf16().chain(std::iter::repeat_n(0, zeros)).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let d = &value.data;
    let (vtype, bytes) = match value.kind {
        RegKind::String => (REG_SZ, wide(d, 1)),
        RegKind::ExpandString => (REG_EXPAND_SZ, wide(d, 1)),
        RegKind::MultiString => (REG_MULTI_SZ, wide(d, if d.is_empty() { 1 } else { 2 })),
        // The first version of this app wrote these numbers with a sign.
        RegKind::DWord => (REG_DWORD, (d.parse::<i64>().map_err(|_| bad())? as u32).to_le_bytes().to_vec()),
        RegKind::QWord => (REG_QWORD, (d.parse::<i128>().map_err(|_| bad())? as u64).to_le_bytes().to_vec()),
        RegKind::Binary => (REG_BINARY, BASE64_STANDARD.decode(d).map_err(|_| bad())?),
        RegKind::None => (REG_NONE, BASE64_STANDARD.decode(d).map_err(|_| bad())?),
    };
    Ok(Raw { bytes: Cow::Owned(bytes), vtype })
}

fn read_key(key: &Key, name: &str) -> io::Result<RegKey> {
    let mut out = RegKey { name: name.to_owned(), ..RegKey::default() };
    for v in key.enum_values() {
        let (name, raw) = v?;
        // A key that can't be read in full can't be backed up, so stop here.
        let (kind, data) = to_text(&raw).ok_or_else(|| io::Error::other(format!("the registry value \"{name}\" is of a kind this app can't back up")))?;
        out.values.push(RegValue { name, kind, data });
    }
    for k in key.enum_keys() {
        let k = k?;
        out.keys.push(read_key(&key.open_subkey_with_flags(&k, KEY_READ)?, &k)?);
    }
    Ok(out)
}

fn write_key(target: &Key, key: &RegKey) -> io::Result<()> {
    for v in &key.values {
        target.set_raw_value(&v.name, &to_raw(v)?)?;
    }
    for k in &key.keys {
        write_key(&target.create_subkey(&k.name)?.0, k)?;
    }
    Ok(())
}

fn peek_at(key: &Key) -> Peek {
    Peek {
        values: key.enum_values().flatten().filter_map(|(name, raw)| Some((name.to_lowercase(), to_text(&raw)?.1))).collect(),
        keys: key.enum_keys().flatten().collect(),
    }
}

impl Registry for WindowsRegistry {
    fn read(&self, path: &str) -> io::Result<Option<RegKey>> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        open(path)?.map(|k| read_key(&k, name)).transpose()
    }

    fn peek(&self, path: &str) -> Option<Peek> {
        Some(peek_at(&open(path).ok()??))
    }

    fn children(&self, path: &str) -> Vec<(String, Peek)> {
        let Ok(Some(key)) = open(path) else { return vec![] };
        key.enum_keys().flatten().filter_map(|name| Some((peek_at(&key.open_subkey_with_flags(&name, KEY_READ).ok()?), name))).map(|(p, n)| (n, p)).collect()
    }

    fn write(&self, path: &str, key: &RegKey) -> io::Result<()> {
        let (hive, sub) = split(path)?;
        write_key(&Key::predef(hive).create_subkey(sub)?.0, key)
    }

    fn delete_tree(&self, path: &str) -> io::Result<()> {
        let (hive, sub) = split(path)?;
        match Key::predef(hive).delete_subkey_all(sub) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_back_as_it_was() {
        let path = format!("HKEY_CURRENT_USER/Software/GameManagerTest-{}/Farm", std::process::id());
        let (hive, sub) = split(&path).unwrap();
        let key = Key::predef(hive).create_subkey(&sub).unwrap().0;
        let raw = |vtype, bytes: &[u8]| Raw { bytes: Cow::Owned(bytes.to_vec()), vtype };
        key.set_value("text", &"hé 100%").unwrap();
        key.set_value("", &"the default value").unwrap();
        key.set_raw_value("expand", &raw(REG_EXPAND_SZ, &"%PATH%\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>())).unwrap();
        key.set_value("number", &0xFFFF_FFFFu32).unwrap();
        key.set_value("long", &u64::MAX).unwrap();
        key.set_value("lines", &vec!["a", "b c"]).unwrap();
        key.set_value("no lines", &Vec::<String>::new()).unwrap();
        key.set_raw_value("bytes", &raw(REG_BINARY, &[0, 1, 255])).unwrap();
        key.set_raw_value("none", &raw(REG_NONE, &[])).unwrap();
        key.create_subkey("Inner/With slash").unwrap().0.set_value("x", &1u32).unwrap();

        let all = |k: &Key| k.enum_values().map(|v| v.unwrap()).map(|(n, r)| (n, r.vtype as u32, r.bytes.into_owned())).collect::<Vec<_>>();
        let before = all(&key);
        assert_eq!(before.len(), 9);
        let r = WindowsRegistry;
        let saved = r.read(&path).unwrap().unwrap();
        let text = saved.values.iter().find(|v| v.name == "expand").unwrap();
        assert_eq!((text.kind, text.data.as_str()), (RegKind::ExpandString, "%PATH%"));
        let inside = r.children(&path);
        assert_eq!((inside.len(), inside[0].0.as_str(), inside[0].1.values["x"].as_str()), (1, "Inner/With slash", "1"));
        assert_eq!(r.value(&path, "NUMBER").as_deref(), Some("4294967295"));

        r.delete_tree(&path).unwrap();
        assert!(r.read(&path).unwrap().is_none() && r.peek(&path).is_none());
        r.delete_tree(&path).unwrap();
        r.write(&path, &saved).unwrap();
        let mut after = all(&Key::predef(hive).open_subkey(&sub).unwrap());
        let mut before = before;
        before.sort();
        after.sort();
        assert_eq!(after, before);
        assert_eq!(r.read(&path).unwrap().unwrap(), saved);

        Key::predef(hive).delete_subkey_all(sub.rsplit_once('\\').unwrap().0).unwrap();
        assert!(r.delete_tree("HKEY_CURRENT_USER").is_err());
        assert!(r.write("HKEY_CLASSES_ROOT/x", &saved).is_err());
    }
}
