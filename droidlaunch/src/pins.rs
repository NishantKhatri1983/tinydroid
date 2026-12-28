//! Five Windows quick-launch slots. Store only local paths, never copy APKs.
use super::*;
pub const COUNT: usize = 5;
pub fn slot(root: &Path, index: usize) -> PathBuf {
    root.join("pins").join(format!("{}.txt", index + 1))
}

pub fn load(root: &Path, index: usize) -> io::Result<Option<PathBuf>> {
    let name = slot(root, index);
    match fs::read_to_string(name) {
        Ok(t) => Ok(Some(PathBuf::from(t.trim_end()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn package(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                ["apk", "xapk", "apks", "apkm", "zip"]
                    .iter()
                    .any(|x| ext.eq_ignore_ascii_case(x))
            })
}

pub fn pin(root: &Path, index: usize, path: &Path) -> io::Result<()> {
    use std::io::Write;
    if !package(path) || !path.is_file() {
        return Err(err("Choose a trusted APK or split package."));
    }
    let s = path
        .to_str()
        .ok_or_else(|| err("Unable to save this Windows path."))?;
    fs::create_dir_all(root.join("pins"))?;
    let dest = slot(root, index);
    let mut file = fs::File::create_new(&dest)?;
    if let Err(e) = file.write_all(s.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(e);
    }
    Ok(())
}

pub fn label(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut label: String = name.chars().take(10).collect();
    if name.chars().count() > 10 {
        label.push('…')
    }
    label.replace('&', "&&")
}

pub fn checked(root: &Path, index: usize, displayed: &Path) -> io::Result<()> {
    if load(root, index)?.as_deref() != Some(displayed) {
        return Err(err(
            "The shortcut changed. Reopen DroidLaunch to refresh it.",
        ));
    }
    Ok(())
}
pub fn launchable(path: &Path) -> io::Result<()> {
    if !package(path) || !path.is_file() {
        return Err(err(
            "This package is unavailable. Unpin it, then choose its new location.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stores_only_paths_and_refuses_overwrite() {
        let root = env::temp_dir().join(format!("droidlaunch-pins-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("My & 音.XAPK");
        fs::write(&path, b"placeholder").unwrap();
        assert!(load(&root, 0).unwrap().is_none());
        pin(&root, 0, &path).unwrap();
        assert_eq!(label(&path), "My && 音");
        assert!(pin(&root, 0, &path).is_err());
        checked(&root, 0, &path).unwrap();
        assert!(checked(&root, 0, &root.join("other.apk")).is_err());
        assert!(launchable(&root.join("app.exe")).is_err());
        fs::remove_file(slot(&root, 0)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"placeholder");
        fs::remove_dir_all(root).unwrap();
    }
}
