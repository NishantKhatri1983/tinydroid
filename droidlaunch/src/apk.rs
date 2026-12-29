//! Read only enough of a local package to identify its Google Play listing.
//! The package name is a hint. It does not establish the publisher or signature.
use super::{err, play};
use flate2::read::DeflateDecoder;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub minimum: Option<u32>,
}

fn word(d: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn int(d: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize)
}

// Only ASCII identifiers are needed. Both pool encodings have variable-length prefixes.
fn string(pool: &[u8], index: usize) -> Option<String> {
    if index >= int(pool, 8)? {
        return None;
    }
    let at = int(pool, 20)? + int(pool, word(pool, 2)? + index * 4)?;
    let d = pool.get(at..)?;
    if int(pool, 16)? & 0x100 != 0 {
        let len = |i: usize| {
            let v = *d.get(i)? as usize;
            if v & 128 == 0 {
                Some((v, i + 1))
            } else {
                Some((((v & 127) << 8) | *d.get(i + 1)? as usize, i + 2))
            }
        };
        let (_, i) = len(0)?;
        let (n, i) = len(i)?;
        if n > 255 || *d.get(i + n)? != 0 {
            return None;
        }
        return Some(std::str::from_utf8(d.get(i..i + n)?).ok()?.to_owned());
    }
    let n = word(d, 0)?;
    if n > 255 || word(d, 2 + n * 2)? != 0 {
        return None;
    }
    let bytes: Vec<_> = d
        .get(2..2 + n * 2)?
        .as_chunks::<2>().0.iter()
        .map(|p| (p[1] == 0 && p[0].is_ascii()).then_some(p[0]))
        .collect::<Option<_>>()?;
    String::from_utf8(bytes).ok()
}

fn manifest(d: &[u8]) -> Option<App> {
    if word(d, 0)? != 3 || int(d, 4)? != d.len() {
        return None;
    }
    let mut rest = d.get(word(d, 2)?..)?;
    let mut pool = None;
    let mut app: Option<App> = None;
    while !rest.is_empty() {
        let (kind, header, size) = (word(rest, 0)?, word(rest, 2)?, int(rest, 4)?);
        if header < 8 || size < header {
            return None;
        }
        let c = rest.get(..size)?;
        rest = &rest[size..];
        if kind == 1 {
            if pool.is_some() || header < 28 {
                return None;
            }
            pool = Some(c);
        }
        if kind != 0x102 {
            continue;
        }
        let p = pool?;
        let tag = string(p, int(c, header + 4)?)?;
        let root = app.is_none();
        if root && tag != "manifest" {
            return None;
        }
        if !root && tag == "application" {
            break;
        }
        if !root && tag != "uses-sdk" {
            continue;
        }
        let start = header + word(c, header + 8)?;
        let step = word(c, header + 10)?;
        let n = word(c, header + 12)?;
        if header < 16 || step < 20 || start + n * step > size {
            return None;
        }
        for a in c[start..start + n * step].chunks_exact(step) {
            let key = string(p, int(a, 4)?)?;
            if root && key == "package" && int(a, 0)? == u32::MAX as usize {
                if app.is_some() || a[15] != 3 {
                    return None;
                }
                let id = string(p, int(a, 16)?)?;
                if !play::valid_package(&id) {
                    return None;
                }
                app = Some(App { id, minimum: None });
            }
            if !root && key == "minSdkVersion" && matches!(a[15], 16 | 17) {
                let level = int(a, 16)? as u32;
                if level > 0 {
                    app.as_mut()?.minimum = Some(level);
                }
            }
        }
        if root && app.is_none() {
            return None;
        }
    }
    app
}

const LIMIT: usize = 4 << 20;
const MANIFEST: &[u8] = b"AndroidManifest.xml";
fn invalid() -> io::Error {
    err(
        "Could not identify the app. Select a valid APK, a bundle with one base APK, or enter the app ID.",
    )
}

struct Entry {
    name: Vec<u8>,
    offset: u64,
    packed: u64,
    method: usize,
    flags: usize,
    size: usize,
    crc: u32,
}
impl Entry {
    fn reader<'a>(&self, f: &'a mut File) -> io::Result<Box<dyn Read + 'a>> {
        f.seek(SeekFrom::Start(self.offset))?;
        let mut h = [0; 30];
        f.read_exact(&mut h)?;
        if !h.starts_with(b"PK\x03\x04")
            || self.flags & 1 != 0
            || word(&h, 6) != Some(self.flags)
            || word(&h, 8) != Some(self.method)
            || word(&h, 26) != Some(self.name.len())
        {
            return Err(invalid());
        }
        let mut name = vec![0; self.name.len()];
        f.read_exact(&mut name)?;
        if name != self.name {
            return Err(invalid());
        }
        f.seek(SeekFrom::Current(word(&h, 28).unwrap() as i64))?;
        let input = f.take(self.packed);
        match self.method {
            0 if self.packed == self.size as u64 => Ok(Box::new(input)),
            8 => Ok(Box::new(DeflateDecoder::new(input))),
            _ => Err(invalid()),
        }
    }
}

fn skip(r: &mut impl BufRead, mut remaining: usize) -> io::Result<()> {
    while remaining > 0 {
        let n = r.fill_buf()?.len().min(remaining);
        if n == 0 {
            return Err(invalid());
        }
        r.consume(n);
        remaining -= n;
    }
    Ok(())
}

// Stream the central directory. Never extract a path or keep a list of all resources.
fn select(f: &mut File) -> io::Result<Entry> {
    let size = f.metadata()?.len();
    let mut tail = vec![0; size.min(65557) as usize];
    f.seek(SeekFrom::End(-(tail.len() as i64)))?;
    f.read_exact(&mut tail)?;
    let at = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| {
            tail[i..].starts_with(b"PK\x05\x06") && word(&tail, i + 20) == Some(tail.len() - i - 22)
        })
        .ok_or_else(invalid)?;
    let end = &tail[at..];
    let (start, len) = (int(end, 16).unwrap() as u64, int(end, 12).unwrap() as u64);
    if start + len > size || len > 64 << 20 {
        return Err(invalid());
    }
    drop(tail);
    f.seek(SeekFrom::Start(start))?;
    let mut dir = BufReader::new(f.take(len));
    let mut best = None;
    let (mut rank, mut tied) = (0, false);
    let mut h = [0; 46];
    let mut name = Vec::new();
    loop {
        if dir.fill_buf()?.is_empty() {
            break;
        }
        dir.read_exact(&mut h)?;
        if !h.starts_with(b"PK\x01\x02") {
            return Err(invalid());
        }
        name.resize(word(&h, 28).unwrap(), 0);
        dir.read_exact(&mut name)?;
        let trailing = word(&h, 30).unwrap() + word(&h, 32).unwrap();
        skip(&mut dir, trailing)?;
        let leaf = name.rsplit(|&b| b == b'/').next().unwrap_or_default();
        let priority = if name == MANIFEST {
            4
        } else if [b"base.apk".as_slice(), b"base-master.apk", b"universal.apk"]
            .iter()
            .any(|s| leaf.eq_ignore_ascii_case(s))
        {
            3
        } else if leaf.len() > 4 && leaf[leaf.len() - 4..].eq_ignore_ascii_case(b".apk") {
            if leaf.starts_with(b"config.")
                || leaf.starts_with(b"split_")
                || leaf.starts_with(b"base-")
            {
                1
            } else {
                2
            }
        } else {
            0
        };
        if priority == 0 || priority < rank {
            continue;
        }
        if priority == rank {
            tied = true;
            continue;
        }
        rank = priority;
        tied = false;
        best = Some(Entry {
            name: name.clone(),
            offset: int(&h, 42).unwrap() as u64,
            packed: int(&h, 20).unwrap() as u64,
            method: word(&h, 10).unwrap(),
            flags: word(&h, 8).unwrap(),
            size: int(&h, 24).unwrap(),
            crc: int(&h, 16).unwrap() as u32,
        });
    }
    if tied || rank < 2 {
        return Err(invalid());
    }
    best.ok_or_else(invalid)
}

fn decode(input: impl Read, check: Option<(u32, usize)>) -> io::Result<App> {
    let mut bytes = Vec::new();
    input.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT
        || check.is_some_and(|(crc, size)| bytes.len() != size || crc32fast::hash(&bytes) != crc)
    {
        return Err(invalid());
    }
    manifest(&bytes).ok_or_else(invalid)
}

// Some bundles compress the entire base APK. Walk its local records until the
// manifest, including streamed deflate manifests. Cap work on oversized bundles.
fn nested(input: impl Read) -> io::Result<App> {
    let mut r = BufReader::new(input.take(128 << 20));
    let mut h = [0; 30];
    let mut name = Vec::new();
    for _ in 0..65535 {
        r.read_exact(&mut h)?;
        if !h.starts_with(b"PK\x03\x04") {
            return Err(invalid());
        }
        let flags = word(&h, 6).unwrap();
        let packed = int(&h, 18).unwrap();
        name.resize(word(&h, 26).unwrap(), 0);
        r.read_exact(&mut name)?;
        let extra = word(&h, 28).unwrap();
        if flags & 1 != 0 {
            return Err(invalid());
        }
        skip(&mut r, extra)?;
        if name == MANIFEST {
            let check =
                (flags & 8 == 0).then(|| (int(&h, 14).unwrap() as u32, int(&h, 22).unwrap()));
            return match word(&h, 8).unwrap() {
                0 if check.is_some() => decode(r.take(packed as u64), check),
                8 => decode(
                    DeflateDecoder::new(r.take(if check.is_some() {
                        packed as u64
                    } else {
                        LIMIT as u64
                    })),
                    check,
                ),
                _ => Err(invalid()),
            };
        }
        if flags & 8 != 0 {
            return Err(invalid());
        }
        skip(&mut r, packed)?;
    }
    Err(invalid())
}

// Ordinary API 32 launches skip nested bundles to avoid decompressing
// the base twice. The legacy override benefits from checking them first.
pub fn preflight(path: &Path, legacy: bool) -> bool {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    ext.eq_ignore_ascii_case("apk")
        || (legacy
            && ["zip", "xapk", "apkm", "apks"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e)))
        || path.is_dir()
}

pub fn inspect(path: &Path) -> io::Result<App> {
    let mut f = if path.is_dir() {
        File::open(path.join("base.apk"))?
    } else {
        File::open(path)?
    };
    let entry = select(&mut f)?;
    let input = entry.reader(&mut f)?;
    if entry.name == MANIFEST {
        if entry.size > LIMIT || entry.packed > LIMIT as u64 {
            return Err(invalid());
        }
        decode(input, Some((entry.crc, entry.size)))
    } else {
        nested(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal binary XML fixtures, built without redistributing Android assets.
    fn xml(utf8: bool, id: &str) -> Vec<u8> {
        fn append(d: &mut Vec<u8>, n: usize) {
            d.extend((n as u32).to_le_bytes());
        }
        let keys = ["manifest", "package", id, "uses-sdk", "minSdkVersion"];
        let mut pool = vec![1, 0, 28, 0, 0, 0, 0, 0];
        append(&mut pool, keys.len());
        append(&mut pool, 0);
        append(&mut pool, if utf8 { 256 } else { 0 });
        append(&mut pool, 28 + keys.len() * 4);
        append(&mut pool, 0);
        let mut data = Vec::new();
        for s in keys {
            append(&mut pool, data.len());
            if utf8 {
                data.extend([s.len() as u8; 2]);
                data.extend(s.bytes());
                data.push(0);
            } else {
                data.extend((s.len() as u16).to_le_bytes());
                for v in s.encode_utf16().chain([0]) {
                    data.extend(v.to_le_bytes());
                }
            }
        }
        pool.extend(data);
        while pool.len() % 4 != 0 {
            pool.push(0);
        }
        let size = pool.len() as u32;
        pool[4..8].copy_from_slice(&size.to_le_bytes());
        let mut d = vec![3, 0, 8, 0];
        append(&mut d, 8 + pool.len() + 112);
        d.extend(pool);
        for (tag, key, kind, value) in [(0, 1, 3, 2), (3, 4, 16, 32)] {
            d.extend([2, 1, 16, 0]);
            for n in [56, 1, usize::MAX, usize::MAX, tag] {
                append(&mut d, n);
            }
            d.extend([20, 0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
            for n in [usize::MAX, key, usize::MAX] {
                append(&mut d, n);
            }
            d.extend([8, 0, 0, kind]);
            append(&mut d, value);
        }
        d
    }
    #[test]
    fn preflight_only_for_relevant_paths() {
        assert!(preflight(Path::new("Demo.APK"), false));
        assert!(!preflight(Path::new("Movie.mp4"), true));
        assert!(!preflight(Path::new("Demo.zip"), false));
        assert!(preflight(Path::new("Demo.ZIP"), true));
    }
    #[test]
    fn app_identity_and_sdk() {
        for encoding in [true, false] {
            let data = xml(encoding, "app.example");
            let expected = App {
                id: "app.example".into(),
                minimum: Some(32),
            };
            assert_eq!(manifest(&data), Some(expected));
            assert!(manifest(&xml(encoding, "app.example --test")).is_none());
            for n in 0..data.len() {
                assert!(manifest(&data[..n]).is_none());
            }
            let mut bad = data.clone();
            bad[12..16].fill(0);
            assert!(manifest(&bad).is_none());
            assert!(decode(&data[..], Some((0, data.len()))).is_err());
        }
    }

    #[test]
    fn nested_manifest_limits() {
        let data = xml(true, "org.sample");
        let mut h = vec![0; 30];
        h[..4].copy_from_slice(b"PK\x03\x04");
        h[14..18].copy_from_slice(&crc32fast::hash(&data).to_le_bytes());
        h[18..22].copy_from_slice(&(data.len() as u32).to_le_bytes());
        h[22..26].copy_from_slice(&(data.len() as u32).to_le_bytes());
        h[26] = MANIFEST.len() as u8;
        h.extend(MANIFEST);
        h.extend(&data);
        assert_eq!(nested(&h[..]).unwrap().id, "org.sample");
        assert!(nested(&h[..h.len() - 1]).is_err());
        h[6] = 1;
        assert!(nested(&h[..]).is_err());
        assert!(decode(std::io::repeat(0), None).is_err());
    }
}
