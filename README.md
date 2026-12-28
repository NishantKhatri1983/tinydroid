# DroidLaunch

Windows x64 launcher written in Rust. The native window uses the Windows message loop and launches the runtime on demand. No startup task or permanent listener is installed.

## Running an app

- Drag a trusted APK, split archive or video onto DroidLaunch. The file picker also accepts APK, XAPK, APKM, APKS and ZIP. Files ending in .mp4, .mkv, .webm, .mov, .avi or .m4v are copied to the Android 12L Movies folder before opening in MX Quiet. Remove unwanted imports there to reclaim disk space.
- Choose **MX Quiet online** to launch Android 12L with networking. Select **Video** in MX, then a show. The regular **MX Quiet** button follows the Allow network setting. Standalone APKs start offline by default.
- Full screen is on by default. Use F11 or Alt+Enter to toggle the Windows runtime. The video player's expand button switches to landscape. Laptop sound is opt-in at launch. The launcher never adjusts system volume.
- The phone buttons use a separate virtual display on one authorized Android device. Sign in on your own device. Alt+F toggles the phone viewer. Its audio option requests capturable playback only. An app may block display mirroring or audio capture. The phone can still produce sound. These shortcuts require the apps to be installed on the phone.
- TinyDroid runs one instance at a time. Close an existing native window before switching Android versions or launch settings. A native launch ends a live viewer started by this launcher.

## Setup

Build with stable Rust for Windows x64 using `cargo build --release --locked`. Run `cargo test --release --locked`. Copy the resulting executable to a folder named DroidLaunch. Its sibling folder tinydroid-mx-test should contain the following local files and directories.

| Location relative to tinydroid-mx-test | Purpose |
| --- | --- |
| source/target/release/tinydroid.exe | Windows host from the API 32 branch |
| native32 | Locally generated Android 12L image |
| runtime/tinydroid-windows/image | Optional Android 11 image |
| td32/data/app/com.mxtech.videoplayer.qt | User-supplied MX Quiet splits |
| td30-launch | Separate Android 11 storage, created on demand |

For optional phone mode, install the [official Windows scrcpy 5.2 release](https://github.com/Genymobile/scrcpy/releases/tag/v5.2) under DroidLaunch/scrcpy-win64-v5.2, with Android platform tools at `C:\Program Files\Android\platform-tools`. Device selection rejects ambiguous connections. No APKs are installed by the phone buttons. Google Play services remain on the phone. This project does not bundle Google services or handle passwords, OTPs, DRM or device certification.

## Shortcuts

```text
DroidLaunch.exe --mx --net
DroidLaunch.exe --mx --net --sound
DroidLaunch.exe --window --android11 --home
DroidLaunch.exe --phone tapo
DroidLaunch.exe --live --net
DroidLaunch.exe --end-view
```

The optional live test opens only the Android display at http://127.0.0.1:18372/ on the laptop. Open the page after starting the viewer. It is interactive and allows one viewer at a time. It always disables audio. The next connection takes over the display. Use only on a trusted machine. Stop it with `--end-view` before leaving the laptop. No network forwarding is required. Keep private accounts and sensitive files out of this experimental runtime.
