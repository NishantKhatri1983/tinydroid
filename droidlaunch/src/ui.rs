use super::*;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide("DroidLaunch").as_ptr(),
            MB_OK,
        );
    }
}
pub fn open_games_page(url: &str) -> io::Result<()> {
    let status = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if status as isize <= 32 {
        return Err(err(
            "Windows could not open the Google Play Games page in your browser.",
        ));
    }
    Ok(())
}
fn pick(h: HWND, movie: bool) -> Option<PathBuf> {
    let filter = wide(if movie {
        "Video files\0*.mp4;*.mkv;*.webm;*.mov;*.avi;*.m4v\0"
    } else {
        "Android packages\0*.apk;*.zip;*.xapk;*.apks;*.apkm\0"
    });
    let mut path = vec![0u16; 32768];
    let mut of = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut of) } == 0 {
        return None;
    }
    Some(OsString::from_wide(&path[..path.iter().position(|x| *x == 0)?]).into())
}
fn find_in_play(h: HWND, path: &std::path::Path) {
    let app = match apk::inspect(path) {
        Ok(app) => app,
        Err(e) => return alert(&e.to_string()),
    };
    offer_play(h, app, "");
}
fn offer_play(h: HWND, app: apk::App, reason: &str) {
    let minimum = app
        .minimum
        .map_or_else(|| "unknown".to_string(), |n| format!("API {n}"));
    let question = format!(
        "{}\nMinimum API for this file: {minimum}.\n\n{reason}Open this app in the Google Play profile? If it is missing, the Play Store will open.\n\nOnly the app ID is used. The file stays on this PC. Check the publisher before installing.",
        app.id
    );
    unsafe {
        SetWindowTextW(GetDlgItem(h, 44), wide(&app.id).as_ptr());
        if MessageBoxW(
            h,
            wide(&question).as_ptr(),
            wide("Find APK in Google Play").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
        {
            start(
                h,
                Target::PlayApp {
                    package: app.id,
                    compact: SendMessageW(GetDlgItem(h, 6), BM_GETCHECK, 0, 0) == 1,
                },
            );
        }
    }
}
fn start(h: HWND, t: Target) {
    let check = |id| unsafe { SendMessageW(GetDlgItem(h, id), BM_GETCHECK, 0, 0) == 1 };
    let mut s = Settings {
        full: check(1),
        audio: check(2),
        legacy: check(3),
        net: check(4),
        import: check(5),
        eco_games: check(7),
    };
    // This check is advisory. An unreadable manifest must not block the
    // ordinary runtime, and videos never go through the APK reader.
    if let Target::File(path) = &t
        && apk::preflight(path, s.legacy)
        && let Ok(app) = apk::inspect(path)
        && let Some(level) = app.minimum
    {
        if level > 32 {
            offer_play(
                h,
                app,
                "Local Android 12L supports API 32. The store may offer a compatible version. ",
            );
            return;
        }
        if s.legacy && level > 30 {
            let question = format!(
                "{} requires API {level}. Android 11 supports API 30.\n\nUse Android 12L for this launch?",
                app.id
            );
            if unsafe {
                MessageBoxW(
                    h,
                    wide(&question).as_ptr(),
                    wide("Choose Android version").as_ptr(),
                    MB_YESNO | MB_ICONQUESTION,
                )
            } != IDYES
            {
                return;
            }
            s.legacy = false;
        }
    }
    let desktop_arg = match &t {
        Target::PlayApp { package, compact } => {
            if !play::valid_package(package) {
                alert(
                    "Enter the Android package ID from a Play Store link, for example org.fossify.math.",
                );
                return;
            }
            Some((
                if *compact {
                    "--play-light-app"
                } else {
                    "--play-app"
                },
                Some(package),
            ))
        }
        Target::GoogleAccount { compact } => Some((
            if *compact {
                "--google-sign-in-light"
            } else {
                "--google-sign-in"
            },
            None,
        )),
        Target::GameSettings { compact } => Some((
            if *compact { "--game-settings-light" } else { "--game-settings" },
            None,
        )),
        Target::GooglePlay { compact } => {
            Some((if *compact { "--play-light" } else { "--play" }, None))
        }
        _ => None,
    };
    if let Some((arg, package)) = desktop_arg {
        // Account services can take a minute to boot. Leave the UI responsive.
        let result = env::current_exe().and_then(|exe| {
            let mut worker = Command::new(exe);
            worker.arg(arg);
            if let Some(id) = package {
                worker.arg(id);
            }
            if s.audio && !matches!(t, Target::GoogleAccount { .. } | Target::GameSettings { .. }) {
                worker.arg("--sound");
            }
            worker.creation_flags(0x08000000).spawn()
        });
        if let Err(e) = result {
            alert(&e.to_string())
        }
        return;
    }
    if let Err(e) = run(t, s) {
        alert(&e.to_string())
    }
}
thread_local! {
    static PINS: std::cell::RefCell<[Option<PathBuf>; pins::COUNT]> = std::cell::RefCell::new(Default::default());
}
fn update_slot(h: HWND, i: usize, path: Option<PathBuf>) {
    let label = path
        .as_deref()
        .map_or_else(|| "+ Add APK".to_owned(), pins::label);
    PINS.with_borrow_mut(|a| a[i] = path);
    unsafe {
        SetWindowTextW(GetDlgItem(h, 30 + i as i32), wide(&label).as_ptr());
    }
}
fn pin_action(h: HWND, id: usize) -> io::Result<()> {
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap();
    let paths = PINS.with_borrow(Clone::clone);
    if id == 17 {
        if paths.iter().all(Option::is_none) {
            return Err(err("Select + Add APK to pin a package first."));
        }
        let choice = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return Err(io::Error::last_os_error());
            }
            for (i, path) in paths.iter().enumerate() {
                if let Some(p) = path {
                    let name = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .replace('&', "&&");
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        i + 1,
                        wide(&format!("Unpin {name}")).as_ptr(),
                    );
                }
            }
            let mut r = RECT::default();
            GetWindowRect(GetDlgItem(h, 17), &mut r);
            let result = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTALIGN,
                r.right,
                r.bottom,
                0,
                h,
                null(),
            );
            DestroyMenu(menu);
            result
        };
        if choice > 0 {
            let i = choice as usize - 1;
            if let Some(Some(p)) = paths.get(i) {
                pins::checked(root, i, p)?;
                fs::remove_file(pins::slot(root, i))?;
                update_slot(h, i, None)
            }
        }
    } else {
        let i = id - 30;
        if let Some(path) = &paths[i] {
            pins::checked(root, i, path)?;
            pins::launchable(path)?;
            start(h, Target::File(path.clone()))
        } else if let Some(path) = pick(h, false) {
            pins::pin(root, i, &path)?;
            update_slot(h, i, Some(path))
        }
    }
    Ok(())
}
unsafe extern "system" fn events(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND => {
                if w >> 16 == 0 {
                    match w & 65535 {
                        i @ (10 | 11) => {
                            if let Some(p) = pick(h, i == 11) {
                                start(h, Target::File(p))
                            }
                        }
                        12 => start(h, Target::Home),
                        13 => start(h, Target::Mx),
                        18 => start(h, Target::TapoLocal),
                        14 => {
                            let settings = Settings {
                                net: true,
                                import: false,
                                eco_games: false,
                                full: SendMessageW(GetDlgItem(h, 1), BM_GETCHECK, 0, 0) == 1,
                                audio: SendMessageW(GetDlgItem(h, 2), BM_GETCHECK, 0, 0) == 1,
                                legacy: false,
                            };
                            if let Err(e) = run(Target::Mx, settings) {
                                alert(&e.to_string())
                            }
                        }
                        i @ (17 | 30..=34) => {
                            if let Err(e) = pin_action(h, i) {
                                alert(&e.to_string())
                            }
                        }
                        15 => start(
                            h,
                            Target::GooglePlay {
                                compact: SendMessageW(GetDlgItem(h, 6), BM_GETCHECK, 0, 0) == 1,
                            },
                        ),
                        16 => start(h, Target::ClashPc),
                        48 => start(
                            h,
                            Target::GoogleAccount {
                                compact: SendMessageW(GetDlgItem(h, 6), BM_GETCHECK, 0, 0) == 1,
                            },
                        ),
                        49 => start(h, Target::GamesProfile),
                        50 => start(
                            h,
                            Target::GameSettings {
                                compact: SendMessageW(GetDlgItem(h, 6), BM_GETCHECK, 0, 0) == 1,
                            },
                        ),
                        47 => {
                            if let Some(path) = pick(h, false) {
                                find_in_play(h, &path)
                            }
                        }
                        i @ (40..=43 | 45) => {
                            let package = if i == 45 {
                                let mut buf = [0u16; 257];
                                let len = GetWindowTextW(
                                    GetDlgItem(h, 44),
                                    buf.as_mut_ptr(),
                                    buf.len() as i32,
                                );
                                if len as usize >= buf.len() - 1 {
                                    alert("The package ID is too long.");
                                    return 0;
                                }
                                String::from_utf16_lossy(&buf[..len as usize])
                                    .trim()
                                    .to_owned()
                            } else {
                                play::SHORTCUTS[i - 40].1.to_owned()
                            };
                            start(
                                h,
                                Target::PlayApp {
                                    package,
                                    compact: SendMessageW(GetDlgItem(h, 6), BM_GETCHECK, 0, 0) == 1,
                                },
                            )
                        }
                        i @ 20..=24 => start(h, Target::Phone(i - 20)),
                        _ => {}
                    }
                }
                0
            }
            WM_DROPFILES => {
                let d = w as HDROP;
                let n = DragQueryFileW(d, 0, null_mut(), 0);
                let mut path = vec![0; n as usize + 1];
                let count = DragQueryFileW(d, 0, path.as_mut_ptr(), n + 1);
                DragFinish(d);
                if count > 0 {
                    start(
                        h,
                        Target::File(OsString::from_wide(&path[..count as usize]).into()),
                    )
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
pub fn show(s: Settings) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let scale = |x: i32| x * GetDpiForSystem() as i32 / 96;
        let instance = GetModuleHandleW(null());
        let class = wide("DroidLaunchWindow");
        let icon = env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|dir| dir.join("icons/DroidLaunch.ico")))
            .map_or(null_mut(), |path| {
                LoadImageW(
                    null_mut(),
                    wide(&path.to_string_lossy()).as_ptr(),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_LOADFROMFILE | LR_DEFAULTSIZE,
                )
            });
        let wc = WNDCLASSW {
            hIcon: icon,
            lpfnWndProc: Some(events),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: scale(574),
            bottom: scale(653),
        };
        AdjustWindowRect(&mut rect, style, 0);
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("DroidLaunch").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        let font = |size, weight| {
            CreateFontW(
                -scale(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Segoe UI").as_ptr(),
            )
        };
        let normal = font(15, 400);
        let title = font(20, 600);
        let add = |id: usize, text: &str, x, y, width, height| {
            let (typ, style) = match id {
                0 | 99 => ("STATIC", 0),
                46 => ("STATIC", 0x12), // SS_ETCHEDFRAME
                1..=7 => ("BUTTON", BS_AUTOCHECKBOX as u32 | WS_TABSTOP),
                44 => ("EDIT", WS_TABSTOP | ES_AUTOHSCROLL as u32),
                _ => ("BUTTON", WS_TABSTOP),
            };
            let control = CreateWindowExW(
                if id == 44 { WS_EX_CLIENTEDGE } else { 0 },
                wide(typ).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                scale(x),
                scale(y),
                scale(width),
                scale(height),
                h,
                id as HMENU,
                instance,
                null(),
            );
            SendMessageW(
                control,
                WM_SETFONT,
                if id == 99 { title } else { normal } as usize,
                1,
            );
            if match id {
                1 => s.full,
                2 => s.audio,
                3 => s.legacy,
                4 => s.net,
                5 => s.import,
                7 => s.eco_games,
                _ => false,
            } {
                SendMessageW(control, BM_SETCHECK, 1, 0);
            }
        };
        add(1, "Full screen", 22, 16, 165, 26);
        add(2, "Laptop sound", 204, 16, 165, 26);
        add(14, "MX Quiet online", 376, 12, 174, 36);
        add(99, "On this PC", 22, 58, 165, 30);
        add(18, "Tapo local", 201, 54, 166, 36);
        add(5, "Keep a video copy", 376, 58, 175, 30);
        add(
            0,
            "Android 12L by default. Drop a trusted APK, split archive or video here.",
            22,
            93,
            535,
            24,
        );
        add(10, "Open APK or ZIP…", 22, 126, 170, 42);
        add(13, "MX Quiet", 201, 126, 166, 42);
        add(11, "Play video…", 376, 126, 174, 42);
        add(12, "Android home", 22, 179, 170, 37);
        add(3, "Android 11", 206, 185, 135, 26);
        add(4, "Allow network", 376, 185, 175, 26);
        add(99, "Pinned apps", 22, 228, 172, 30);
        add(7, "Local games at 30 fps", 206, 228, 225, 28);
        add(17, "Unpin...", 450, 224, 100, 30);
        let exe = env::current_exe().ok();
        for i in 0..pins::COUNT {
            add(30 + i, "+ Add APK", 22 + i as i32 * 107, 264, 100, 36);
            if let Some(root) = exe.as_deref().and_then(Path::parent) {
                match pins::load(root, i) {
                    Ok(Some(path)) => update_slot(h, i, Some(path)),
                    Ok(None) => {}
                    Err(e) => alert(&e.to_string()),
                }
            }
        }
        add(99, "Google Play", 22, 314, 139, 30);
        add(6, "Light mode", 166, 314, 110, 30);
        add(48, "Google sign-in", 286, 309, 139, 36);
        add(15, "Play Store", 433, 309, 117, 36);
        for (i, (label, _)) in play::SHORTCUTS.iter().enumerate() {
            add(40 + i, label, 22 + i as i32 * 134, 352, 126, 36);
        }
        add(0, "App ID", 22, 404, 55, 26);
        add(44, "", 81, 401, 326, 27);
        add(46, "", 79, 399, 330, 31);
        // EM_SETCUEBANNER displays a hint only while the edit control is empty.
        SendMessageW(
            GetDlgItem(h, 44),
            0x1501,
            1,
            wide("e.g. org.fossify.math").as_ptr() as isize,
        );
        add(45, "Open app", 416, 396, 134, 36);
        add(47, "Find APK in Play\u{2026}", 22, 439, 137, 36);
        add(50, "Game settings", 165, 439, 126, 36);
        add(49, "Profile (web)", 297, 439, 116, 36);
        add(16, "Clash PC (web)", 419, 439, 131, 36);
        add(99, "From your Android phone", 22, 487, 520, 30);
        add(
            0,
            "Use an authorized phone for sign-in. Alt+F toggles full screen.",
            22,
            521,
            535,
            23,
        );
        for (i, (label, _, _)) in PHONE.iter().enumerate() {
            add(
                20 + i,
                label,
                22 + (i as i32 % 3) * 179,
                553 + (i as i32 / 3) * 48,
                170,
                39,
            );
        }
        DragAcceptFiles(h, 1);
        ShowWindow(h, SW_SHOWNORMAL);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(normal);
        DeleteObject(title);
        if !icon.is_null() && UnregisterClassW(class.as_ptr(), instance) != 0 {
            DestroyIcon(icon);
        }
    }
}
