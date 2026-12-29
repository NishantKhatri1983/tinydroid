//! Google sign-in stays in Google's own Play Store image, in a separate AVD.
//! No account fields, ADB input, clipboard forwarding or T3 screen sharing.
use super::*;
const SERIAL: &str = "emulator-5588";
const NAME: &str = "DroidLaunch_Desktop_36";
const IMAGE: &str = "system-images/android-36/google_apis_playstore/x86_64";
pub const PROFILE_URL: &str = "https://play.google.com/games/profile";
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Destination<'a> {
    Store,
    SignIn,
    GameSettings,
    App(&'a str),
}

const SIGN_IN: &[&str] = &[
    "-s",
    SERIAL,
    "shell",
    "am",
    "start",
    "--user",
    "0",
    "-a",
    "android.settings.ADD_ACCOUNT_SETTINGS",
    "--esa",
    "account_types",
    "com.google",
    "-p",
    "com.android.settings",
];

// The API 36 emulator can finish booting before its default route works.
// Filter inside Android so no Wi-Fi names or connection details leave the guest.
const NETWORK_STATUS: &str = r"dumpsys connectivity | sed -n -e 's/^Active default network: \([0-9][0-9]*\).*/default \1/p' -e 's/^ *NetworkAgentInfo{network{\([0-9][0-9]*\)} .*IS_VALIDATED[ ;&].*/valid \1/p'";

fn validated_default(status: &str) -> bool {
    let mut defaults = status
        .lines()
        .filter_map(|s| s.trim().strip_prefix("default "));
    let Some(id) = defaults.next() else {
        return false;
    };
    !id.is_empty()
        && id.bytes().all(|c| c.is_ascii_digit())
        && defaults.next().is_none()
        && status
            .lines()
            .any(|s| s.trim().strip_prefix("valid ") == Some(id))
}

fn wait_for_network(adb: &Path, name: &str) -> io::Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(30) {
        verify_target(adb, name)?;
        if adb_query(adb, &["-s", SERIAL, "shell", NETWORK_STATUS])
            .is_ok_and(|s| validated_default(&s))
        {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(1250));
    }
    Err(err(
        "Android could not confirm internet access. Check Wi-Fi in the Android window, then retry Google sign-in or use the Play Store.",
    ))
}

fn started(result: &str) -> bool {
    result
        .lines()
        .any(|line| line.trim_start().starts_with("Starting:"))
        && !result.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("Error:")
                || line.starts_with("Error type")
                || line.contains("Exception")
        })
}

const SERVICES_ACTION: &str = "com.android.settings.action.EXTRA_SETTINGS";
const GAMES_ACTION: &str = "com.google.android.gms.games.ui.settings.LAUNCH_GAMES_SETTINGS_V2";
const GMS: &str = "com.google.android.gms";

fn game_settings(adb: &Path, name: &str) -> io::Result<()> {
    // Games settings closes immediately without an eligible account. Keep
    // Google's own sign-in and All services screen underneath that activity.
    let services = adb_query(
        adb,
        &["-s", SERIAL, "shell", "am", "start", "-W", "--user", "0", "-a", SERVICES_ACTION, "-p", GMS],
    )?;
    if !started(&services) || !services.lines().any(|l| l.trim() == "Status: ok") {
        return Err(err("Open Android Settings and choose Google, then All services and Play Games."));
    }
    // This optional action varies by Play services version. Resolve only in
    // Google's package. Never inspect the user's accounts or decide eligibility.
    verify_target(adb, name)?;
    let found = adb_query(
        adb,
        &["-s", SERIAL, "shell", "cmd", "package", "resolve-activity", "--brief", "--user", "0", "-a", GAMES_ACTION, "-p", GMS],
    )?;
    if component(&found, GMS)?.is_some() {
        let result = adb_query(
            adb,
            &["-s", SERIAL, "shell", "am", "start", "--user", "0", "-a", GAMES_ACTION, "-p", GMS],
        )?;
        if !started(&result) {
            return Err(err("In Google services, choose All services and look for Play Games."));
        }
    }
    Ok(())
}

fn open_app(adb: &Path, name: &str, destination: Destination<'_>) -> io::Result<()> {
    verify_target(adb, name)?;
    let target = match destination {
        Destination::Store => "com.android.vending",
        Destination::App(id) => id,
        Destination::GameSettings => return game_settings(adb, name),
        Destination::SignIn => {
            // Android Settings hands off to the Google account provider. No
            // account listing, credentials or authentication results cross ADB.
            let result = adb_query(adb, SIGN_IN)?;
            if !started(&result) {
                return Err(err(
                    "Android could not start Google sign-in. Open Play Store to sign in.",
                ));
            }
            return Ok(());
        }
    };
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
    if !started(&result) {
        return Err(err(
            "Android could not open this app or its Play Store page. Check the Android window.",
        ));
    }
    Ok(())
}

pub fn launch(audio: bool, compact: bool, destination: Destination<'_>) -> io::Result<()> {
    if matches!(destination, Destination::App(p) if !valid_package(p)) {
        return Err(err("Enter an Android package ID such as org.fossify.math."));
    }
    let mut cmd = desktop(audio, compact)?;
    if destination == Destination::App(TAPO) {
        // Avoid the Vulkan path that stalled during Tapo onboarding.
        cmd.args(["-feature", "-Vulkan"]);
    }
    launch_on(&adb_path()?, NAME, cmd, destination)
}

fn launch_on(
    adb: &Path,
    name: &str,
    mut cmd: Command,
    destination: Destination<'_>,
) -> io::Result<()> {
    // A successful name check identifies a running emulator without listing
    // devices. On a failed probe distinguish a missing device from an occupied
    // port before starting a new one. Never use an implicit device.
    let mut verified = verify_target(adb, name);
    let mut child = if verified.is_ok() {
        None
    } else {
        let devices = adb_query(adb, &["devices"])?;
        if devices.lines().any(|s| s.split_whitespace().next() == Some(SERIAL)) {
            return verified;
        }
        Some(cmd.spawn()?)
    };
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(90) {
        if let Some(process) = &mut child
            && process.try_wait()?.is_some_and(|code| !code.success())
        {
            return Err(err(
                "Emulator startup failed. Check hardware acceleration and whether the Play device is already open.",
            ));
        }
        if child.is_none() && verified.is_err() {
            return verified;
        }
        if verified.is_ok()
            && adb_query(
                adb,
                &["-s", SERIAL, "shell", "getprop", "sys.boot_completed"],
            )
            .is_ok_and(|v| v.trim() == "1")
        {
            // Never retry an account request after a possible handoff.
            if matches!(destination, Destination::SignIn | Destination::GameSettings) {
                wait_for_network(adb, name)?;
                return open_app(adb, name, destination);
            }
            // Query the package manager as soon as Android is ready. Retry if
            // startup is still in progress instead of charging every launch 9s.
            for _ in 0..4 {
                if open_app(adb, name, destination).is_ok() {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            return open_app(adb, name, destination);
        }
        std::thread::sleep(std::time::Duration::from_millis(1250));
        verified = verify_target(adb, name);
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
        let mismatch = launch_on(&adb, NAME, Command::new("no-cold-boot.exe"), Destination::Store).unwrap_err();
        assert!(mismatch.to_string().contains("Another emulator"));
        open_app(&adb, "DroidLaunch_Play_36", Destination::Store).unwrap();
    }
    #[test]
    fn wait_for_the_current_network() {
        assert!(validated_default(
            "default 100\r\nvalid 101\r\nvalid 100\r\n"
        ));
        for output in [
            "",
            "default 100",
            "valid 100",
            "default 100\nvalid 1000",
            "default 100\nvalid 101",
            "default 100\ndefault 101\nvalid 100",
            "default unknown\nvalid unknown",
        ] {
            assert!(!validated_default(output));
        }
    }
    #[test]
    fn android_start_response() {
        assert!(started(
            "Starting: Intent { act=android.settings.ADD_ACCOUNT_SETTINGS }"
        ));
        assert!(started(
            "Starting: Intent { ... }\nWarning: Activity not started, task brought to the front"
        ));
        for response in [
            "",
            "Error: no activity",
            "Starting: ...\nError type 3",
            "Starting: ...\njava.lang.SecurityException: denied",
        ] {
            assert!(!started(response));
        }
    }
    #[test]
    fn google_account_request_is_scoped() {
        assert_eq!(&SIGN_IN[..3], &["-s", SERIAL, "shell"]);
        assert!(SIGN_IN.ends_with(&[
            "-a",
            "android.settings.ADD_ACCOUNT_SETTINGS",
            "--esa",
            "account_types",
            "com.google",
            "-p",
            "com.android.settings",
        ]));
        assert_eq!(PROFILE_URL, "https://play.google.com/games/profile");
    }
    #[test]
    #[ignore = "requires the isolated, signed-out Google Play test emulator"]
    fn google_account_handoff() {
        assert_eq!(env::var("ADB_SERVER_SOCKET").as_deref(), Ok("tcp:5043"));
        let adb =
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
        let test_name = "DroidLaunch_Play_36";
        let mut emulator = Command::new(
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("emulator/emulator.exe"),
        );
        let mut args = options(false, true);
        args[1] = test_name;
        emulator
            .args(args)
            .args([
                "-no-window",
                "-camera-back",
                "none",
                "-camera-front",
                "none",
                "-feature",
                "-Vulkan",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x08000000);
        launch_on(&adb, test_name, emulator, Destination::SignIn).unwrap();
        assert!(open_app(&adb, NAME, Destination::SignIn).is_err());
        // A Google error screen has the same package as the sign-in flow.
        // Inspect only the activity name, never form contents or accounts.
        let mut stable = 0;
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let foreground = adb_query(
                &adb,
                &[
                    "-s",
                    SERIAL,
                    "shell",
                    // A transition can have no resumed activity. sed still
                    // exits successfully on an empty match, unlike grep.
                    "dumpsys activity activities | sed -n '/topResumedActivity/p'",
                ],
            )
            .unwrap();
            if foreground
                .contains(" com.google.android.gms/.auth.uiflows.minutemaid.MinuteMaidActivity")
            {
                stable += 1;
                if stable == 6 {
                    return;
                }
            } else {
                stable = 0;
            }
        }
        panic!("The sign-in activity did not settle on the test image");
    }
    #[test]
    #[ignore = "requires the isolated, signed-out Google Play test emulator"]
    fn signed_out_game_settings() {
        assert_eq!(env::var("ADB_SERVER_SOCKET").as_deref(), Ok("tcp:5043"));
        let adb =
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
        let name = "DroidLaunch_Play_36";
        verify_target(&adb, name).unwrap();
        assert!(open_app(&adb, NAME, Destination::GameSettings).is_err());
        launch_on(&adb, name, Command::new("no-cold-boot.exe"), Destination::GameSettings).unwrap();
        let mut settled = 0;
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let count = adb_query(&adb, &["-s", SERIAL, "shell",
                "dumpsys activity activities | grep topResumedActivity | grep -c ' com[.]google[.]android[.]gms/.*GoogleSettingsActivity' || true"
            ]).unwrap();
            if count.trim() == "1" {
                settled += 1;
                if settled == 3 {
                    return;
                }
            } else {
                settled = 0;
            }
        }
        panic!("Google services did not remain visible on the signed-out test device");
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
            open_app(&adb, "DroidLaunch_Play_36", Destination::App(package)).unwrap();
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
                        // Android can have no resumed activity during handoff.
                        // An empty sample resets the streak, not the test.
                        "dumpsys activity activities | sed -n '/topResumedActivity/p'",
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
    #[ignore = "requires Fossify Calculator on the running isolated Play test device"]
    fn warm_play_launch() {
        assert_eq!(env::var("ADB_SERVER_SOCKET").as_deref(), Ok("tcp:5043"));
        let adb =
            PathBuf::from(env::var_os("ANDROID_HOME").unwrap()).join("platform-tools/adb.exe");
        let name = "DroidLaunch_Play_36";
        verify_target(&adb, name).unwrap();
        for _ in 0..5 {
            let start = std::time::Instant::now();
            launch_on(
                &adb,
                name,
                Command::new("no-cold-boot.exe"),
                Destination::App("org.fossify.math"),
            )
            .unwrap();
            println!("launch_us={}", start.elapsed().as_micros());
        }
        let resumed = adb_query(
            &adb,
            &["-s", SERIAL, "shell", "dumpsys activity activities | grep topResumedActivity | grep -c ' org[.]fossify[.]math/'"],
        ).unwrap();
        assert_eq!(resumed.trim(), "1");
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
