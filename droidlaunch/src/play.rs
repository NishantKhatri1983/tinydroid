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

pub const TAPO: &str = "com.tplink.iot";
pub const SHORTCUTS: [(&str, &str); 4] = [
    ("Tapo on PC", TAPO),
    ("Prime Video", "com.amazon.avod.thirdpartyclient"),
    ("JioHotstar", "in.startv.hotstar"),
    ("Clash of Clans", "com.supercell.clashofclans"),
];

// ADB joins its shell arguments into a remote command. Validate both values
// from Windows and the component name returned by Android before using them.
pub fn valid_package(id: &str) -> bool {
    id.len() <= 255
        && id.contains('.')
        && id.split('.').all(|part| {
            part.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

fn component<'a>(response: &'a str, package: &str) -> io::Result<Option<&'a str>> {
    if response.trim() == "No activity found" {
        return Ok(None);
    }
    let last = response.lines().last().unwrap_or("").trim();
    if let Some((owner, class)) = last.split_once('/') {
        let class = class.strip_prefix('.').unwrap_or(class);
        if owner == package
            && class.split('.').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
            })
        {
            return Ok(Some(last));
        }
    }
    Err(err(
        "Android returned an unexpected launcher activity. Open the app from the Android home screen.",
    ))
}

fn open_app(adb: &Path, name: &str, package: Option<&str>) -> io::Result<()> {
    verify_target(adb, name)?;
    let target = package.unwrap_or("com.android.vending");
    if !valid_package(target) {
        return Err(err("Enter an Android package ID such as org.fossify.math."));
    }
    let found = adb_query(
        adb,
        &[
            "-s",
            SERIAL,
            "shell",
            "cmd",
            "package",
            "resolve-activity",
            "--brief",
            "--user",
            "0",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
            "-p",
            target,
        ],
    )?;
    let result = match component(&found, target)? {
        Some(activity) => adb_query(
            adb,
            &[
                "-s",
                SERIAL,
                "shell",
                "am",
                "start",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
                "-f",
                "0x10200000",
                "-n",
                &format!("'{activity}'"),
            ],
        )?,
        None if target == "com.android.vending" => {
            return Err(err("The Play Store is not ready in this Android profile."));
        }
        // The user decides whether to install, sign in or purchase inside the Store.
        None => adb_query(
            adb,
            &[
                "-s",
                SERIAL,
                "shell",
                "am",
                "start",
                "--user",
                "0",
                "-a",
                "android.intent.action.VIEW",
                "-d",
                &format!("https://play.google.com/store/apps/details?id={target}"),
                "-p",
                "com.android.vending",
            ],
        )?,
    };
    if result.contains("Error:") || !result.contains("Starting:") {
        return Err(err(
            "Android could not open this app or its Play Store page. Check the Android window.",
        ));
    }
    Ok(())
}

pub fn launch(audio: bool, compact: bool, package: Option<&str>) -> io::Result<()> {
    if package.is_some_and(|p| !valid_package(p)) {
        return Err(err("Enter an Android package ID such as org.fossify.math."));
    }
    let mut cmd = desktop(audio, compact)?;
    if package == Some(TAPO) {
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
        return open_app(&adb, NAME, package);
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
            // Query the package manager as soon as Android is ready. Retry if
            // startup is still in progress instead of charging every launch 9s.
            for _ in 0..4 {
                if open_app(&adb, NAME, package).is_ok() {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            return open_app(&adb, NAME, package);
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
        open_app(&adb, "DroidLaunch_Play_36", None).unwrap();
    }
    #[test]
    fn validate_play_routes() {
        for (_, id) in SHORTCUTS {
            assert!(valid_package(id))
        }
        for v in ["org.fossify.math", "abc.X1_y2", "net.gsantner.markor"] {
            assert!(valid_package(v))
        }
        for v in [
            "",
            "a",
            "a.2b",
            "a..b",
            ".example",
            "abc.",
            "com.game -p other",
            "x.y/z",
            "x.y;cmd",
            "x.y&more",
            "x.y\n",
            "x.y'",
        ] {
            assert!(!valid_package(v))
        }
        let p = "org.fossify.math";
        let ok = "org.fossify.math/.activities.SplashActivity.Green";
        assert_eq!(
            component(&format!("priority=0\r\n{ok}\r\n"), p).unwrap(),
            Some(ok)
        );
        assert_eq!(component("No activity found\n", p).unwrap(), None);
        for s in [
            "",
            "Some error",
            "other.pkg/.Activity",
            "org.fossify.math/.A;exit",
            "org.fossify.math/.A'",
            "org.fossify.math/..Foo",
        ] {
            assert!(component(s, p).is_err())
        }
        assert!(component("org.fossify.math/.Main$Start", p).is_ok());
    }
    #[test]
    #[ignore = "requires the isolated test emulator with Fossify Calculator and Markor installed"]
    fn launch_sample_apps() {
        assert_eq!(env::var("ADB_SERVER_SOCKET").as_deref(), Ok("tcp:5043"));
        let adb =
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
        let samples = env::var_os("DROIDLAUNCH_TEST_APKS");
        let missing = if samples.is_some() {
            "org.fossify.clock"
        } else {
            "com.supercell.clashofclans"
        };
        for id in ["org.fossify.math", "net.gsantner.markor", missing] {
            let file = match id {
                "org.fossify.math" => "Calculator.apk",
                "net.gsantner.markor" => "markor.apk",
                _ => "Clock.apk",
            };
            let app = samples
                .as_ref()
                .map(|dir| apk::inspect(&PathBuf::from(dir).join(file)).unwrap());
            let package = app.as_ref().map_or(id, |app| app.id.as_str());
            assert_eq!(package, id);
            open_app(&adb, "DroidLaunch_Play_36", Some(package)).unwrap();
            let expected = if id == missing {
                "com.android.vending"
            } else {
                id
            };
            // A splash screen can briefly own the foreground, then start
            // onboarding over the next test. Wait for the package to settle.
            let mut consecutive = 0;
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let focus = adb_query(
                    &adb,
                    &[
                        "-s",
                        SERIAL,
                        "shell",
                        "dumpsys activity activities | grep topResumedActivity",
                    ],
                )
                .unwrap();
                if focus.contains(&format!(" {expected}/")) {
                    consecutive += 1;
                    if consecutive == 3 {
                        break;
                    }
                } else {
                    consecutive = 0;
                }
            }
            assert_eq!(consecutive, 3, "Expected foreground package {expected}");
        }
    }
    #[test]
    fn launch_configuration() {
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
