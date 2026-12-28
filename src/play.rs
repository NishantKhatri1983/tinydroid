//! Google sign-in stays in Google's own Play Store image, in a separate AVD.
//! No account fields, ADB input, clipboard forwarding or T3 screen sharing.
use super::*;
const SERIAL: &str = "emulator-5588";
const NAME: &str = "DroidLaunch_Desktop_36";
const IMAGE: &str = "system-images/android-36/google_apis_playstore/x86_64";
pub const CLASH_URL: &str =
    "https://play.google.com/pc-store/games/details?id=com.supercell.clashofclans&sredirect=1";

fn setting<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    let mut matches = content.lines().filter_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim())
    });
    let one = matches.next()?;
    matches.next().is_none().then_some(one)
}
fn official_image(config: &str, source: &str) -> bool {
    setting(config, "tag.id") == Some("google_apis_playstore")
        && matches!(setting(config, "PlayStore.enabled"), Some("yes" | "true"))
        && matches!(setting(config, "hw.audioInput"), Some("no" | "false"))
        && setting(config, "image.sysdir.1")
            .is_some_and(|s| s.replace('\\', "/").trim_end_matches('/') == IMAGE)
        && setting(source, "AndroidVersion.ApiLevel") == Some("36")
        && setting(source, "SystemImage.TagId") == Some("google_apis_playstore")
        && setting(source, "SystemImage.Abi") == Some("x86_64")
}
fn options(audio: bool, compact: bool) -> Vec<&'static str> {
    let mut v = vec![
        "-avd",
        NAME,
        "-port",
        "5588",
        "-no-snapshot",
        "-no-boot-anim",
        "-no-metrics",
        "-cores",
        "2",
        "-gpu",
        "auto",
    ];
    if compact {
        v.extend(["-lowram", "-memory", "2048"]);
    }
    if !audio {
        v.push("-no-audio")
    }
    v
}
fn prepare(sdk: &Path, avds: &Path, audio: bool, compact: bool) -> io::Result<Command> {
    let exe = sdk.join("emulator/emulator.exe");
    let image = sdk.join(IMAGE);
    if !exe.is_file() || !image.join("system.img").is_file() {
        return Err(err(
            "Install the Android Emulator and API 36 Google Play x86_64 image in ANDROID_HOME.",
        ));
    }
    let ini = fs::read_to_string(avds.join(format!("{NAME}.ini")))
        .map_err(|_| err("Run Setup-Play.ps1 once to create the desktop Play device."))?;
    let folder = avds.join(format!("{NAME}.avd"));
    let path = setting(&ini, "path").ok_or_else(|| err("Missing desktop device path."))?;
    if fs::canonicalize(path)? != fs::canonicalize(&folder)? {
        return Err(err(
            "The desktop profile points to another device. Check its AVD configuration.",
        ));
    }
    let config = fs::read_to_string(folder.join("config.ini"))?;
    let source = fs::read_to_string(image.join("source.properties"))?;
    if !official_image(&config, &source) {
        return Err(err(
            "Expected an Android 16 Google Play profile with microphone input disabled.",
        ));
    }
    let mut c = Command::new(exe);
    c.current_dir(sdk.join("emulator"))
        .env("ANDROID_HOME", sdk)
        .env("ANDROID_SDK_ROOT", sdk)
        .env("ANDROID_AVD_HOME", avds)
        .args(options(audio, compact))
        .creation_flags(0x08000000);
    Ok(c)
}
pub fn desktop(audio: bool, compact: bool) -> io::Result<Command> {
    let sdk = env::var_os("ANDROID_HOME")
        .map(PathBuf::from)
        .ok_or_else(|| err("Set ANDROID_HOME to the Android SDK."))?;
    let home = env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| err("Missing Windows user profile."))?;
    prepare(&sdk, &home.join(".android/avd"), audio, compact)
}
fn verify_target(adb: &Path, name: &str) -> io::Result<()> {
    let id = adb_query(adb, &["-s", SERIAL, "emu", "avd", "name"])?;
    if id.lines().next().map(str::trim) != Some(name) {
        return Err(err(
            "Another emulator is using port 5588. No app was opened.",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub enum App {
    Store,
    Tapo,
}

impl App {
    fn destination(self) -> (&'static str, &'static str) {
        match self {
            Self::Store => ("-p", "com.android.vending"),
            // Tapo 3.23 resolves through PackageManager but rejects a package-only launch.
            Self::Tapo => ("-n", "com.tplink.iot/.view.welcome.StartupActivity"),
        }
    }
}

fn open_app(adb: &Path, name: &str, app: App) -> io::Result<()> {
    verify_target(adb, name)?;
    let (selector, target) = app.destination();
    let result = adb_query(
        adb,
        &[
            "-s",
            SERIAL,
            "shell",
            "am",
            "start",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
            "-f",
            "0x10200000",
            selector,
            target,
        ],
    )?;
    if result.contains("Error:") || !result.contains("Starting:") {
        return Err(err(match app {
            App::Store => {
                "Google Play did not open automatically. Open Play Store in the Android window."
            }
            App::Tapo => {
                "Tapo could not open. Install TP-Link Tapo in the desktop Android profile first."
            }
        }));
    }
    Ok(())
}

pub fn launch(audio: bool, compact: bool, app: App) -> io::Result<()> {
    let mut cmd = desktop(audio, compact)?;
    if matches!(app, App::Tapo) {
        // Avoid the Vulkan path that stalled during Tapo onboarding.
        cmd.args(["-feature", "-Vulkan"]);
    }
    let adb = adb_path()?;
    // Never use an implicit device, even when the phone is the sole connected target.
    let devices = adb_query(&adb, &["devices"])?;
    if devices
        .lines()
        .any(|s| s.split_whitespace().next() == Some(SERIAL))
    {
        return open_app(&adb, NAME, app);
    }
    let mut child = cmd.spawn()?;
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(90) {
        if child.try_wait()?.is_some_and(|code| !code.success()) {
            return Err(err(
                "Emulator startup failed. Check hardware acceleration and whether the Play device is already open.",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(1250));
        if verify_target(&adb, NAME).is_ok()
            && adb_query(
                &adb,
                &["-s", SERIAL, "shell", "getprop", "sys.boot_completed"],
            )
            .is_ok_and(|v| v.trim() == "1")
        {
            // Android can announce boot completion before the Store launcher
            // activity resolves. Let Play services finish initialising first.
            std::thread::sleep(std::time::Duration::from_secs(9));
            for _ in 0..4 {
                if open_app(&adb, NAME, app).is_ok() {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            return open_app(&adb, NAME, app);
        }
    }
    Err(err(
        "Android is taking longer than expected. Open the app in its window once startup finishes.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    const CONF: &str = "tag.id=google_apis_playstore\nPlayStore.enabled=yes\nhw.audioInput=no\nimage.sysdir.1=system-images\\android-36\\google_apis_playstore\\x86_64\\\r\n";
    const SRC: &str = "AndroidVersion.ApiLevel=36\nSystemImage.TagId=google_apis_playstore\nSystemImage.Abi=x86_64\n";
    #[test]
    fn reject_incompatible_images() {
        assert!(official_image(CONF, SRC));
        for (key, value) in [
            ("playstore", "other"),
            ("enabled=yes", "enabled=no"),
            ("audioInput=no", "audioInput=yes"),
            ("android-36", "android-34"),
        ] {
            assert!(!official_image(&CONF.replace(key, value), SRC))
        }
        assert!(!official_image(
            CONF,
            &SRC.replace("google_apis_playstore", "google_apis")
        ));
        assert!(!official_image(&format!("{CONF}hw.audioInput=yes\n"), SRC));
    }
    #[test]
    #[ignore = "requires the isolated DroidLaunch_Play_36 test profile and its own ADB server"]
    fn play_device_integration() {
        assert_eq!(env::var("ADB_SERVER_SOCKET").as_deref(), Ok("tcp:5043"));
        let adb =
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
        assert!(verify_target(&adb, NAME).is_err());
        open_app(&adb, "DroidLaunch_Play_36", App::Store).unwrap();
    }
    #[test]
    fn launch_configuration() {
        assert_eq!(
            App::Tapo.destination(),
            ("-n", "com.tplink.iot/.view.welcome.StartupActivity")
        );
        assert_eq!(App::Store.destination(), ("-p", "com.android.vending"));
        let quiet = options(false, false);
        assert!(!quiet.contains(&"-lowram"));
        let light = options(false, true);
        assert!(
            light
                .windows(3)
                .any(|v| v == ["-lowram", "-memory", "2048"])
        );
        assert!(light.contains(&"-no-audio"));
        assert!(!light.contains(&"-wipe-data"));
        assert_eq!(&quiet[..2], ["-avd", NAME]);
        assert!(quiet.contains(&"-no-audio"));
        assert!(quiet.contains(&"-no-snapshot"));
        assert!(!quiet.contains(&"-wipe-data"));
        assert!(!options(true, false).contains(&"-no-audio"));
        assert!(!quiet.contains(&"-no-window"));
    }
}
