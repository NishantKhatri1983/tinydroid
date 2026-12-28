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
pub fn clash_pc() -> io::Result<()> {
    let status = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(play::CLASH_URL).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if status as isize <= 32 {
        return Err(err(
            "Windows could not open the Google Play Games listing in your browser.",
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
fn start(h: HWND, t: Target) {
    let check = |id| unsafe { SendMessageW(GetDlgItem(h, id), BM_GETCHECK, 0, 0) == 1 };
    let s = Settings {
        full: check(1),
        audio: check(2),
        legacy: check(3),
        net: check(4),
    };
    if matches!(t, Target::GooglePlay) {
        // Account services can take a minute to boot. Leave the UI responsive.
        let result = env::current_exe().and_then(|exe| {
            let mut worker = Command::new(exe);
            worker.arg("--play");
            if s.audio {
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
                        14 => {
                            let settings = Settings {
                                net: true,
                                full: SendMessageW(GetDlgItem(h, 1), BM_GETCHECK, 0, 0) == 1,
                                audio: SendMessageW(GetDlgItem(h, 2), BM_GETCHECK, 0, 0) == 1,
                                legacy: false,
                            };
                            if let Err(e) = run(Target::Mx, settings) {
                                alert(&e.to_string())
                            }
                        }
                        15 => start(h, Target::GooglePlay),
                        16 => start(h, Target::ClashPc),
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
        let wc = WNDCLASSW {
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
            bottom: scale(572),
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
                1..=4 => ("BUTTON", BS_AUTOCHECKBOX as u32 | WS_TABSTOP),
                _ => ("BUTTON", WS_TABSTOP),
            };
            let control = CreateWindowExW(
                0,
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
                _ => false,
            } {
                SendMessageW(control, BM_SETCHECK, 1, 0);
            }
        };
        add(1, "Full screen", 22, 16, 165, 26);
        add(2, "Laptop sound", 204, 16, 165, 26);
        add(14, "MX Quiet online", 376, 12, 174, 36);
        add(99, "On this PC", 22, 58, 520, 30);
        add(
            0,
            "Drop a trusted APK, split archive or video here. F11 toggles full screen.",
            22,
            93,
            535,
            24,
        );
        add(10, "Open APK or ZIP…", 22, 126, 170, 42);
        add(13, "MX Quiet", 201, 126, 166, 42);
        add(11, "Import video…", 376, 126, 174, 42);
        add(12, "Android home", 22, 179, 170, 37);
        add(3, "Android 11", 206, 185, 135, 26);
        add(4, "Allow network", 376, 185, 175, 26);
        add(
            0,
            "Default is Android 12L, offline. Imported videos are copied into Movies.",
            22,
            229,
            535,
            26,
        );
        add(99, "Google Play on this PC", 22, 262, 520, 30);
        add(
            0,
            "Separate Android 16 device. Sign in inside Play Store. Internet required.",
            22,
            297,
            535,
            24,
        );
        add(15, "Start Google Play device", 22, 330, 255, 39);
        add(16, "Clash of Clans on PC (web)", 286, 330, 264, 39);
        add(99, "From your Android phone", 22, 389, 520, 30);
        add(
            0,
            "Use an authorized phone for sign-in. Alt+F toggles full screen.",
            22,
            423,
            535,
            23,
        );
        for (i, (label, _, _)) in PHONE.iter().enumerate() {
            add(
                20 + i,
                label,
                22 + (i as i32 % 3) * 179,
                455 + (i as i32 / 3) * 48,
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
    }
}
