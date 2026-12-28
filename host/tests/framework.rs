//! Run explicitly with TINYDROID_SYS set to a generated image. No ADB or network.
use std::{env, fs, path::PathBuf, process::Command, time::{SystemTime, UNIX_EPOCH}};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
#[ignore = "requires the Android image and exclusive use of the TinyDroid device"]
fn renders_home_without_a_crash() {
    let image = PathBuf::from(env::var_os("TINYDROID_SYS").expect("set TINYDROID_SYS"));
    let image = std::path::absolute(image).unwrap();
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = env::temp_dir().join(format!("tinydroid-home-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scratch = Scratch(dir);
    let result = Command::new(env!("CARGO_BIN_EXE_tinydroid"))
        .current_dir(&scratch.0)
        .arg("--sys").arg(image)
        .args(["--data", "data", "--offline", "--no-adb", "--size", "360x640", "--dpi", "160",
               "--script", "wait 1800; shot home.png"])
        .output().unwrap();
    let log = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    assert!(result.status.success() && log.contains("id.tinydroid.home.Home"), "{log}");
    for fatal in ["Crash(", "FATAL EXCEPTION", "panicked at", "exit 10"] {
        assert!(!log.contains(fatal), "{log}");
    }
    // A successful frame callback alone used to leave just the status bar visible.
    let bytes = fs::read(scratch.0.join("home.png")).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((frame.width, frame.height), (360, 640));
    let channels = frame.color_type.samples();
    let mut colors = std::collections::HashSet::new();
    for y in (64..540).step_by(4) {
        for x in (0..360).step_by(4) {
            let offset = y * frame.line_size + x * channels;
            colors.insert(&pixels[offset..offset + channels]);
        }
    }
    assert!(colors.len() > 16, "empty launcher below the status bar");
}
