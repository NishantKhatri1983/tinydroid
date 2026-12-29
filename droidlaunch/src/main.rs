#![windows_subsystem = "windows"]
use std::{
    env, fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
mod apk;
mod pins;
mod play;
mod ui;
const MX: &str = "/data/app/com.mxtech.videoplayer.qt";
const ADB: &str = r"C:\Program Files\Android\platform-tools\adb.exe";
const PHONE: [(&str, &str, &str); 5] = [
    ("Tapo", "tapo", "com.tplink.iot"),
    (
        "Prime Video",
        "prime",
        "com.amazon.avod.thirdpartyclient.pvx",
    ),
    ("JioHotstar", "hotstar", "in.startv.hotstar"),
    ("Clash of Clans", "clash", "com.supercell.clashofclans"),
    ("MX Quiet", "mx", "com.mxtech.videoplayer.qt"),
];
#[derive(Clone, Copy)]
struct Settings {
    full: bool,
    audio: bool,
    legacy: bool,
    net: bool,
    import: bool,
    eco_games: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            full: true,
            audio: false,
            legacy: false,
            net: false,
            import: false,
            eco_games: false,
        }
    }
}
enum Target {
    Home,
    Mx,
    TapoLocal,
    Live,
    File(PathBuf),
    Phone(usize),
    GooglePlay { compact: bool },
    PlayApp { package: String, compact: bool },
    GoogleAccount { compact: bool },
    GameSettings { compact: bool },
    GamesProfile,
    ClashPc,
}
fn err(s: &str) -> io::Error {
    io::Error::other(s)
}
fn adb_path() -> io::Result<PathBuf> {
    let installed = PathBuf::from(ADB);
    if installed.is_file() {
        return Ok(installed);
    }
    env::var_os("ANDROID_HOME")
        .map(PathBuf::from)
        .map(|p| p.join("platform-tools/adb.exe"))
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| err("Install Android SDK platform tools or set ANDROID_HOME."))
}
fn adb_query(adb: &Path, args: &[&str]) -> io::Result<String> {
    use std::{os::windows::io::AsRawHandle, process::Stdio};
    use windows_sys::Win32::{Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT}, System::Threading::WaitForSingleObject};
    let mut child = Command::new(adb)
        .creation_flags(0x08000000)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Wait for this process to signal instead of waking up every 40 ms.
    // SAFETY: child owns the process handle for the entire wait.
    let wait = unsafe { WaitForSingleObject(child.as_raw_handle(), 4000) };
    if wait != WAIT_OBJECT_0 {
        let error = if wait == WAIT_TIMEOUT {
            err("ADB did not respond within four seconds. Verify the device connection and try again.")
        } else {
            io::Error::last_os_error()
        };
        // End this query only. Other applications may share the ADB server.
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(err(
            "ADB request failed. Check the Android platform tools and device connection.",
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| err("Invalid response from ADB."))
}
fn device(text: &str) -> io::Result<&str> {
    let mut ids = text.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let id = fields.next()?;
        if fields.next() != Some("device")
            || id.starts_with("emulator-")
            || id.starts_with("localhost:")
            || id
                .parse::<std::net::SocketAddr>()
                .is_ok_and(|addr| addr.ip().is_loopback())
            || fields.any(|f| {
                f.starts_with("product:sdk_gphone")
                    || f.starts_with("model:sdk_gphone")
                    || f.starts_with("device:emu64")
            })
        {
            return None;
        }
        Some(id)
    });
    let id = ids.next().ok_or_else(|| {
        err("Connect and authorize one Android phone for USB or wireless debugging.")
    })?;
    if ids.next().is_some() {
        return Err(err(
            "Several devices are connected. Leave only the intended phone connected.",
        ));
    }
    Ok(id)
}
fn phone_args(index: usize, s: Settings) -> Vec<String> {
    let (name, _, app) = PHONE[index];
    let size = if index == 0 {
        "720x1280/280"
    } else {
        "1280x720/240"
    };
    let mut a = vec![
        format!("--new-display={size}"),
        format!("--start-app={app}"),
        format!("--window-title=DroidLaunch  |  {name}"),
        "--no-clipboard-autosync".into(),
        "--max-fps=30".into(),
        "--video-bit-rate=5M".into(),
    ];
    if s.full {
        a.push("--fullscreen".into())
    }
    a.push(
        if s.audio {
            "--audio-source=playback"
        } else {
            "--no-audio"
        }
        .into(),
    );
    a
}
fn video(
    cmd: &mut Command,
    path: &Path,
    data: &Path,
    ext: &str,
    import: bool,
) -> io::Result<String> {
    let folder = data.join("storage/emulated/0/Movies");
    fs::create_dir_all(&folder)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let name = format!("dl-{stamp}.{ext}");
    let dst = folder.join(&name);
    if import {
        let mut input = fs::File::open(path)?;
        let mut output = fs::File::create_new(&dst)?;
        if let Err(e) = io::copy(&mut input, &mut output) {
            drop(output);
            let _ = fs::remove_file(dst);
            return Err(e);
        }
    } else {
        if dst.try_exists()? {
            return Err(err(
                "A file with this name already exists. Try opening the video again.",
            ));
        }
        let path = path.canonicalize()?;
        let path = path
            .to_str()
            .ok_or_else(|| err("Unsupported Windows path. Use Keep a copy."))?;
        cmd.arg("--video-file").arg(format!("{name}={path}"));
    }
    Ok(format!(
        "{MX} intent:///storage/emulated/0/Movies/{name}#Intent;scheme=file;type=video/{ext};action=android.intent.action.VIEW;component=com.mxtech.videoplayer.qt/com.mxtech.videoplayer.ad.ActivityScreen;end"
    ))
}
fn local(base: &Path, t: Target, s: Settings) -> io::Result<Command> {
    let live = matches!(t, Target::Live);
    let data = if matches!(t, Target::TapoLocal) {
        if s.legacy {
            return Err(err(
                "Tapo local uses a separate Android 12L profile. Turn off Android 11 first.",
            ));
        }
        base.join("tapo-native")
    } else {
        base.join(if s.legacy { "td30-launch" } else { "td32" })
    };
    let sys = base.join(if s.legacy {
        "runtime/tinydroid-windows/image"
    } else {
        "native32"
    });
    let system = sys.join("system");
    match system.metadata() {
        Ok(info) if info.is_dir() => {}
        Ok(_) => return Err(err(&format!("Expected an Android system folder at {}", system.display()))),
        Err(e) => {
            return Err(io::Error::new(
                e.kind(),
                format!("Cannot open the Android system folder {}. {e}", system.display()),
            ));
        }
    }
    let mut c = Command::new(base.join("source/target/release/tinydroid.exe"));
    c.current_dir(base)
        .arg("--sys")
        .arg(sys)
        .arg("--data")
        .arg(&data)
        .args([
            "--no-adb",
            if s.net { "--net" } else { "--offline" },
            "--size",
            if live { "360x640" } else { "720x1280" },
            "--dpi",
            if live { "160" } else { "320" },
        ])
        .env("TINYDROID_AUDIO", if s.audio && !live { "1" } else { "0" })
        .env("TINYDROID_FULLSCREEN", if s.full { "1" } else { "0" });
    if s.eco_games {
        c.args(["--prop", "debug.tinydroid.eco=1"]);
    }
    let mx = || {
        if s.legacy || !data.join(&MX[1..]).is_dir() {
            Err(err(
                "Install MX Quiet in the Android 12L profile first. Turn off Android 11 for playback.",
            ))
        } else {
            Ok(())
        }
    };
    match t {
        Target::Home => {}
        Target::TapoLocal => {
            let installed = format!("/data/app/{}", play::TAPO);
            let dir = data.join(&installed[1..]);
            let app = apk::inspect(&dir).map_err(|_| err(
                "Tapo local needs a trusted installation in tapo-native/data/app/com.tplink.iot. Use Tapo on PC for the separate Google Play profile."
            ))?;
            if app.id != play::TAPO || app.minimum.is_some_and(|api| api > 32) {
                return Err(err(
                    "The selected installation is not Tapo for Android 12L.",
                ));
            }
            // Login may open a web page. Keep WebView available when networking is enabled.
            if !s.net {
                c.env("TINYDROID_BROWSER", "").env("TINYDROID_WEBVIEW2", "");
            }
            c.args(["--open", &installed]);
        }
        Target::Mx | Target::Live => {
            if live {
                c.args(["--serve", "18372"])
                    .env("TINYDROID_VIEW_LEASE", base.join(".droidlaunch-view"));
            }
            mx()?;
            c.args(["--open", MX]);
        }
        Target::File(p) => {
            let p = std::path::absolute(p)?;
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if p.is_dir() && p.join("base.apk").is_file() {
                c.arg(p);
            } else if !p.is_file() {
                return Err(err("Select a local APK, split archive or video."));
            } else {
                match ext.as_str() {
                    "apk" | "zip" | "xapk" | "apks" | "apkm" => {
                        c.arg(p);
                    }
                    "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => {
                        mx()?;
                        // Offline local playback needs no browser processes. Keep
                        // WebView available for the library, login and other APKs.
                        if !s.net {
                            c.env("TINYDROID_BROWSER", "").env("TINYDROID_WEBVIEW2", "");
                        }
                        let intent = video(&mut c, &p, &data, &ext, s.import)?;
                        c.arg("--open").arg(intent);
                    }
                    _ => {
                        return Err(err(
                            "Unsupported file. Choose an APK, split archive or video.",
                        ));
                    }
                }
            }
        }
        Target::Phone(_)
        | Target::GooglePlay { .. }
        | Target::ClashPc
        | Target::GameSettings { .. }
        | Target::GamesProfile
        | Target::GoogleAccount { .. }
        | Target::PlayApp { .. } => {
            unreachable!()
        }
    }
    Ok(c)
}
fn stop_view(base: &Path) -> io::Result<()> {
    let file = base.join(".droidlaunch-view");
    if !file.try_exists()? {
        return Ok(());
    }
    if fs::read(&file)? != b"DroidLaunch viewer v1" {
        return Err(err("Unexpected viewer marker. Check your runtime folder."));
    }
    fs::remove_file(file)?;
    // The guest flushes its storage during the next one-second maintenance cycle.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    Ok(())
}
fn run(t: Target, s: Settings) -> io::Result<()> {
    match t {
        Target::GooglePlay { compact } => {
            return play::launch(s.audio, compact, play::Destination::Store);
        }
        Target::GoogleAccount { compact } => {
            return play::launch(false, compact, play::Destination::SignIn);
        }
        Target::PlayApp { package, compact } => {
            return play::launch(s.audio, compact, play::Destination::App(&package));
        }
        Target::GameSettings { compact } => {
            return play::launch(false, compact, play::Destination::GameSettings);
        }
        Target::ClashPc => return ui::open_games_page(play::CLASH_URL),
        Target::GamesProfile => return ui::open_games_page(play::PROFILE_URL),
        _ => {}
    }
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap();
    let base = root.join("../tinydroid-mx-test");
    let live = matches!(t, Target::Live);
    let phone = matches!(t, Target::Phone(_));
    let mut cmd = if let Target::Phone(i) = t {
        let adb = adb_path()?;
        let devices = adb_query(&adb, &["devices", "-l"])?;
        let id = device(&devices)?;
        let dir = root.join("scrcpy-win64-v5.2");
        if !dir.join("scrcpy.exe").is_file() {
            return Err(err(
                "Install the Windows scrcpy 5.2 package alongside DroidLaunch to use phone mode.",
            ));
        }
        let mut c = Command::new(dir.join("scrcpy.exe"));
        c.current_dir(dir)
            .env("ADB", adb)
            .arg(format!("--serial={id}"))
            .args(phone_args(i, s));
        c
    } else {
        local(&base, t, s)?
    };
    if !phone {
        stop_view(&base)?;
    }
    let marker = base.join(".droidlaunch-view");
    if live {
        use std::io::Write;
        fs::File::create_new(&marker)?.write_all(b"DroidLaunch viewer v1")?;
    }
    if let Err(e) = cmd.creation_flags(0x08000000).spawn() {
        if live {
            let _ = fs::remove_file(marker);
        }
        return Err(e);
    }
    Ok(())
}
fn main() {
    let mut s = Settings::default();
    let mut args = env::args_os().skip(1);
    let mut target = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--sound") => s.audio = true,
            Some("--import") => s.import = true,
            Some("--eco-games") => s.eco_games = true,
            Some("--window") => s.full = false,
            Some("--android11") => s.legacy = true,
            Some("--net") => s.net = true,
            Some("--home") => target = Some(Target::Home),
            Some("--mx") => target = Some(Target::Mx),
            Some("--live") => target = Some(Target::Live),
            Some("--tapo-local") => target = Some(Target::TapoLocal),
            Some("--tapo-pc") => {
                target = Some(Target::PlayApp {
                    package: play::TAPO.into(),
                    compact: false,
                })
            }
            Some("--inspect-apk" | "--play-apk" | "--play-light-apk") => {
                let result = args
                    .next()
                    .ok_or_else(|| err("Choose a local APK or archive."))
                    .and_then(|file| apk::inspect(Path::new(&file)));
                if arg == "--inspect-apk" {
                    match result {
                        Ok(app) => println!("{} {}", app.id, app.minimum.unwrap_or(0)),
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                    return;
                }
                match result {
                    Ok(app) => {
                        target = Some(Target::PlayApp {
                            package: app.id,
                            compact: arg == "--play-light-apk",
                        })
                    }
                    Err(e) => {
                        ui::alert(&e.to_string());
                        std::process::exit(1);
                    }
                }
            }
            Some("--play-app" | "--play-light-app") => {
                let package = args
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .unwrap_or_default();
                target = Some(Target::PlayApp {
                    package,
                    compact: arg == "--play-light-app",
                });
            }
            Some("--play") => target = Some(Target::GooglePlay { compact: false }),
            Some("--play-light") => target = Some(Target::GooglePlay { compact: true }),
            Some("--google-sign-in" | "--google-sign-in-light") => {
                target = Some(Target::GoogleAccount {
                    compact: arg == "--google-sign-in-light",
                })
            }
            Some("--game-settings" | "--game-settings-light") => {
                target = Some(Target::GameSettings {
                    compact: arg == "--game-settings-light",
                })
            }
            Some("--games-profile") => target = Some(Target::GamesProfile),
            Some("--clash-pc") => target = Some(Target::ClashPc),
            Some("--check-play") => std::process::exit(if play::desktop(false, false).is_ok() {
                0
            } else {
                1
            }),
            Some("--end-view") => {
                let base = env::current_exe()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("../tinydroid-mx-test");
                if let Err(e) = stop_view(&base) {
                    ui::alert(&e.to_string());
                    std::process::exit(1)
                }
                return;
            }
            Some("--phone") => {
                let name = args.next().unwrap_or_default();
                let Some(i) = PHONE.iter().position(|x| name == x.1) else {
                    ui::alert("Choose tapo, prime, hotstar, clash or mx.");
                    return;
                };
                target = Some(Target::Phone(i));
            }
            Some("--check") => {
                let base = env::current_exe()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("../tinydroid-mx-test");
                let ok = local(&base, Target::Mx, s)
                    .is_ok_and(|c| Path::new(c.get_program()).is_file())
                    && local(&base, Target::Home, Settings { legacy: true, ..s }).is_ok();
                std::process::exit(if ok { 0 } else { 1 })
            }
            _ => target = Some(Target::File(arg.into())),
        }
    }
    if let Some(t) = target {
        if let Err(e) = run(t, s) {
            ui::alert(&e.to_string());
            std::process::exit(1);
        }
    } else {
        ui::show(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_authorized_device() {
        assert_eq!(
            device("List of devices attached\nemulator-5554 device\nphone device\n").unwrap(),
            "phone"
        );
        assert!(device("phone unauthorized\n").is_err());
        assert!(device("127.0.0.1:5555 device\n[::1]:5555 device\nlocalhost:5555 device").is_err());
        assert_eq!(
            device("virtual device product:sdk_gphone64_x86_64\nphone device model:Phone").unwrap(),
            "phone"
        );
        assert_eq!(
            device("192.168.5.10:45678 device product:phone").unwrap(),
            "192.168.5.10:45678"
        );
        assert!(device("phone device\nother device\n").is_err());
    }
    #[test]
    fn quiet_default_for_all_profiles() {
        for i in 0..PHONE.len() {
            let args = phone_args(i, Settings::default());
            assert!(args.contains(&"--no-audio".into()) && args.contains(&"--fullscreen".into()));
            let args = phone_args(
                i,
                Settings {
                    audio: true,
                    full: false,
                    ..Settings::default()
                },
            );
            assert!(
                args.contains(&"--audio-source=playback".into())
                    && !args.contains(&"--fullscreen".into())
            )
        }
    }
    #[test]
    fn live_view_remains_silent_even_when_desktop_audio_is_enabled() {
        let d = env::temp_dir().join(format!("droidlaunch-live-{}", std::process::id()));
        fs::create_dir_all(d.join("native32/system")).unwrap();
        fs::create_dir_all(d.join("td32/data/app/com.mxtech.videoplayer.qt")).unwrap();
        let c = local(
            &d,
            Target::Live,
            Settings {
                audio: true,
                net: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(c.get_args().any(|a| a == "--serve"));
        assert!(
            c.get_envs()
                .any(|(k, v)| k == "TINYDROID_AUDIO" && v.unwrap() == "0")
        );
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_offline_file_playback_skips_browser_helpers() {
        let d = env::temp_dir().join(format!("droidlaunch-video-{}", std::process::id()));
        fs::create_dir_all(d.join("native32/system")).unwrap();
        fs::create_dir_all(d.join("td32/data/app/com.mxtech.videoplayer.qt")).unwrap();
        let movie = d.join("sample.mp4");
        let apk = d.join("app.apk");
        fs::write(&movie, b"video").unwrap();
        fs::write(&apk, b"package").unwrap();
        for (target, net, skip) in [
            (Target::File(movie.clone()), false, true),
            (Target::File(movie), true, false),
            (Target::File(apk), false, false),
            (Target::Mx, false, false),
            (Target::Mx, true, false),
        ] {
            let cmd = local(
                &d,
                target,
                Settings {
                    net,
                    ..Default::default()
                },
            )
            .unwrap();
            for key in ["TINYDROID_BROWSER", "TINYDROID_WEBVIEW2"] {
                assert_eq!(
                    cmd.get_envs()
                        .any(|(k, v)| k == key && v.is_some_and(|s| s.is_empty())),
                    skip
                );
            }
            assert!(!cmd.get_args().any(|a| a == "--play" || a == "--play-light"));
            assert!(
                cmd.get_envs()
                    .any(|(k, v)| k == "TINYDROID_AUDIO" && v.unwrap() == "0")
            );
        }
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn direct_playback_and_explicit_import() {
        let d = env::temp_dir().join(format!("droidlaunch-movies-{}", std::process::id()));
        fs::create_dir_all(d.join("native32/system")).unwrap();
        fs::create_dir_all(d.join("td32/data/app/com.mxtech.videoplayer.qt")).unwrap();
        let path = d.join("a = b.MP4");
        fs::write(&path, b"movie").unwrap();
        let movies = d.join("td32/storage/emulated/0/Movies");
        for import in [false, true] {
            let cmd = local(
                &d,
                Target::File(path.clone()),
                Settings {
                    import,
                    ..Default::default()
                },
            )
            .unwrap();
            let args = cmd
                .get_args()
                .map(|a| a.to_str().unwrap())
                .collect::<Vec<_>>();
            let intent = args.last().unwrap();
            let name = intent
                .split("/Movies/")
                .nth(1)
                .unwrap()
                .split('#')
                .next()
                .unwrap();
            assert!(!intent.contains("a = b"));
            assert_eq!(movies.read_dir().unwrap().count(), usize::from(import));
            if import {
                assert!(!args.contains(&"--video-file"));
                assert_eq!(fs::read(movies.join(name)).unwrap(), b"movie");
            } else {
                let index = args.iter().position(|s| *s == "--video-file").unwrap();
                let (alias, source) = args[index + 1].split_once('=').unwrap();
                assert_eq!(alias, name);
                assert_eq!(Path::new(source), path.canonicalize().unwrap());
                assert!(!args.contains(&"--share"));
            }
        }
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn tapo_profile_never_falls_back_to_a_different_installation() {
        let root = std::env::temp_dir().join(format!("dl-tapo-{}", std::process::id()));
        let sys = root.join("native32/system");
        fs::create_dir_all(&sys).unwrap();
        let settings = Settings::default();
        assert!(
            local(&root, Target::TapoLocal, settings)
                .unwrap_err()
                .to_string()
                .contains("trusted installation")
        );
        let legacy = Settings {
            legacy: true,
            ..settings
        };
        assert!(
            local(&root, Target::TapoLocal, legacy)
                .unwrap_err()
                .to_string()
                .contains("Turn off Android 11")
        );
        assert!(!root.join("tapo-native").exists());
        fs::remove_dir(sys).unwrap();
        fs::remove_dir(root.join("native32")).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn optional_game_budget() {
        for enabled in [false, true] {
            let s = Settings {
                eco_games: enabled,
                ..Settings::default()
            };
            let root = std::env::temp_dir().join(format!("dl-game-{}", std::process::id()));
            fs::create_dir_all(root.join("native32/system")).unwrap();
            let cmd = local(&root, Target::Home, s).unwrap();
            let args = cmd.get_args().collect::<Vec<_>>();
            assert_eq!(
                args.windows(2)
                    .any(|p| p[0] == "--prop" && p[1] == "debug.tinydroid.eco=1"),
                enabled
            );
            assert!(!args.iter().any(|arg| *arg == "--fps"));
            assert_eq!(phone_args(0, s), phone_args(0, Settings::default()));
            fs::remove_dir(root.join("native32/system")).unwrap();
            fs::remove_dir(root.join("native32")).unwrap();
            fs::remove_dir(root).unwrap();
        }
    }
    #[test]
    fn local_switches() {
        let d = env::temp_dir().join(format!("droidlaunch-test-{}", std::process::id()));
        fs::create_dir_all(d.join("native32/system")).unwrap();
        let c = local(&d, Target::Home, Settings::default()).unwrap();
        assert!(c.get_args().any(|a| a == "--offline"));
        assert!(c.get_args().any(|a| a == "--no-adb"));
        assert!(
            c.get_envs()
                .any(|(k, v)| k == "TINYDROID_AUDIO" && v.unwrap() == "0")
        );
        assert!(
            c.get_envs()
                .any(|(k, v)| k == "TINYDROID_FULLSCREEN" && v.unwrap() == "1")
        );
        fs::remove_dir_all(d).unwrap();
    }
}
