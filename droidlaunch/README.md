# DroidLaunch

Windows x64 launcher written in Rust. The native window uses the Windows message loop and launches the runtime on demand. No startup task or permanent listener is installed.

## Running an app

- Drag a trusted APK, split archive or video onto DroidLaunch. The file picker also accepts APK, XAPK, APKM, APKS and ZIP. **Play video** accepts .mp4, .mkv, .webm, .mov, .avi and .m4v files. MX Quiet reads the selected file through a temporary read-only Movies entry. Only that file is mapped. Close the player before editing or moving the original. MX can still save its own history or cache. The Windows source path is present in the local process arguments.
- When you reopen MX after closing a temporary local video, Android skips the expired file and resumes the previous screen or the app launcher. The clip may still be listed in MX history. Open the original video again from Windows to play it.
- Select **Keep a video copy** or pass `--import` to copy a video to Android 12L Movies for later use. Removing that copy leaves the original on your PC. Use the matching Windows runtime with `--video-file` support for direct playback.
- In **Pinned apps**, use **+ Add APK** to save a trusted package in one of five slots. Click its button to launch with the current Android version, network, full screen and sound settings. **Unpin** removes the shortcut and leaves the package untouched. These slots store local paths in the `pins` directory beside the launcher. Moving a package requires pinning its new location. Pinning does not verify the publisher or protect against replacement of the file.
- Opening an offline local video starts MX without the optional Chrome and WebView2 helpers for that session. Embedded web pages will be unavailable until you reopen the app normally. The MX catalog, other APKs and network-enabled imports retain their normal web support.
- Choose **MX Quiet online** to launch Android 12L with networking. Select **Video** in MX, then a show. The regular **MX Quiet** button follows the Allow network setting. Standalone APKs start offline by default.
- Full screen is on by default. Use F11 or Alt+Enter to toggle the Windows runtime. The video player's expand button switches to landscape. Laptop sound is opt-in at launch. The launcher never adjusts system volume.
- With sound off, the Rust runtime keeps Android's playback clock, markers, underrun counts and effects running. A queued 48 kHz stream with no effects and no fractional position can advance in batches. Other rates still resample. With sound on, the mixer reuses a scratch buffer and drops it after unusually large updates. The retained scratch space is limited to 32 KiB per runtime. Audio decoding and video rendering still run.
- **Tapo local** uses Android 12L with its own data folder. Place a trusted, complete Tapo installation (`base.apk` and all required splits) under `tinydroid-mx-test/tapo-native/data/app/com.tplink.iot/`. The launcher checks the package ID and minimum Android version. These checks do not establish publisher identity. Leave **Android 11** off. Select **Allow network** for sign-in. The profile keeps its own data across launches and does not inherit any accounts from the phone or Google Play. Opening the login activity was verified. A complete sign-in in this lightweight profile is still unverified.
- **Tapo on PC** opens the installed TP-Link Tapo app in the optional Android 16 desktop profile. Install it there first through Google Play or a trusted installation from your own device. On a cold start, this shortcut disables Vulkan and uses the selected memory profile. If the desktop emulator is already running, its existing memory, graphics and audio settings stay active. Complete sign-in and two-step verification inside Tapo. The launcher does not request or store your credentials.
- The phone buttons use a separate virtual display on one authorized Android device. Sign in on your own device. Alt+F toggles the phone viewer. Its audio option requests capturable playback only. An app may block display mirroring or audio capture. The phone can still produce sound. These shortcuts require the apps to be installed on the phone.
- TinyDroid runs one instance at a time. Close an existing native window before switching Android versions or launch settings. A native launch ends a live viewer started by this launcher.

## Quiet mixer experiment

This branch is for evaluation. The default Windows installation stayed on the previous release. In an isolated optimized Rust loop with 10 ms stereo blocks, 500 seconds of synthetic 48 kHz audio and no effects, the median elapsed time for muted queue consumption and mixing fell from 80.87 ms to 1.15 ms over three runs. That saves about 0.16 ms per second of playback in this component.

The full app measurements did not establish an overall improvement. Each row gives the median of four release runs with an unchanged Android 12L video player, local 960 ? 540 H.264 video with stereo AAC, network off and sound output disabled. The two builds alternated order between pairs. The CPU column covers the Windows runtime process including startup. Peak memory is its working set. The last memory sample came from the runtime before exit.

| Test | Build | CPU seconds | Peak MiB | Last MiB | Screen updates/s |
|---|---|---:|---:|---:|---:|
| 11 s, normal scheduling | Previous | 4.61 | 94.8 | 49.9 | 28.45 |
| 11 s, normal scheduling | Trial | 4.94 | 100.6 | 51.1 | 28.20 |
| 25 s, same eight logical CPUs | Previous | 5.66 | 95.6 | 53.6 | 28.05 |
| 25 s, same eight logical CPUs | Trial | 6.39 | 99.4 | 51.6 | 28.00 |

The longer test varied from 3.80 to 6.91 CPU seconds for the previous build and 5.80 to 9.58 for the trial. A separate WAV capture verified a 440 Hz tone on either side of a muted interval. The comparison did not exercise physical speakers.

## Setup

Build with stable Rust for Windows x64 using `cargo build --release --locked`. Run `cargo test --release --locked`. Copy the resulting executable to a folder named DroidLaunch. Its sibling folder tinydroid-mx-test should contain the following local files and directories.

| Location relative to tinydroid-mx-test | Purpose |
| --- | --- |
| source/target/release/tinydroid.exe | Windows host from the API 32 branch |
| native32 | Locally generated Android 12L image |
| runtime/tinydroid-windows/image | Optional Android 11 image |
| td32/data/app/com.mxtech.videoplayer.qt | User-supplied MX Quiet splits |
| tapo-native/data/app/com.tplink.iot | Optional Tapo base APK and splits in a separate 12L profile |
| td30-launch | Separate Android 11 storage, created on demand |

For optional phone mode, install the [official Windows scrcpy 5.2 release](https://github.com/Genymobile/scrcpy/releases/tag/v5.2) under DroidLaunch/scrcpy-win64-v5.2, with Android platform tools at `C:\Program Files\Android\platform-tools`. Device selection rejects ambiguous connections. No APKs are installed by the phone buttons. In phone mode, Google Play services remain on the phone. This project does not bundle Google services or handle passwords, OTPs, DRM or device certification.

## Choosing an Android version

Opening an APK or split directory in the Windows UI checks the manifest when available. If Android 11 is selected and the app requires API 31 or 32, you can use Android 12L for that one launch. A higher minimum offers the separate Play profile. Declining cancels the launch. Default local launches skip this check for nested bundles to avoid decompressing the base twice. Explicit Android 11 selection checks those bundles too. An unreadable manifest leaves the normal local launch path available. The minimum version alone cannot establish compatibility.

## Google Play on Windows

The Google emulator is optional. Launching a local APK, video, MX Quiet or Android home keeps it closed. **Play Store** opens the Google Play app in a separate Android 16 environment for local development and debugging. **Light mode** requests 2048 MiB of guest RAM for any PC app shortcut. Leaving it clear uses the configured 2560 MiB. Close the Android window to apply changes to memory, graphics or sound. The launcher reuses an existing session.

### Google sign-in and Play Games

1. Select **Google sign-in** to add a Google account to the separate Android 16 device. This uses Android's [add-account screen with the Google account type](https://developer.android.com/reference/android/provider/Settings#ACTION_ADD_ACCOUNT). On a cold launch laptop audio starts disabled. The launcher waits for Android to boot and allows up to 30 seconds for Android to validate its default network. If this check fails, open Play Store inside the Android window after connectivity returns. An already running emulator retains its sound setting. If Google offers a carrier lookup, **Skip** takes you to manual sign-in.
2. Enter account information and complete any verification inside Google's Android screens. Adding an account makes it available to Google apps in this desktop profile. DroidLaunch does not request your password or code, read the accounts, or check which account was added. If already signed in, open **Play Store** directly.
3. Open **Games profile (web)** to manage your [Google Play Games profile](https://support.google.com/googleplay/answer/14641155?hl=en) in the Windows browser. The browser and the Android device have separate sessions. Choose the same Google account if you want the same profile. In the Android Play Store you can also use the profile icon, then Settings, General and Play Games profile. [Automatic game sign-in](https://support.google.com/googleplay/answer/3129346?hl=en) depends on the game and your Google settings.
4. Use **Clash of Clans (web)** for the [Windows route supported by Supercell](https://support.supercell.com/clash-of-clans/en/articles/clash-of-clans-clash-royale-now-on-pc-with-google-play-games.html). It opens the official game listing. The Google Play Games Windows client may require a separate installation and login. Confirm the correct village or [Supercell ID](https://support.supercell.com/clash-of-clans/en/articles/supercell-id-about.html) in the game before linking progress. The separate **Clash of Clans** app shortcut checks the Android test device and falls back to its Store. There is no guarantee that this emulator is accepted by the game.

### Opening an installed app or a Store listing

Use **Tapo on PC**, **Prime Video**, **JioHotstar** or **Clash of Clans** in the Google Play section to open an installed app. For other apps, paste the package ID from the `id=` parameter of a Play Store link in **App ID**, then select **Open app**. For example, use `org.fossify.math` for Fossify Calculator. The launcher asks the Android package manager for that app's launcher activity. If Android reports none, DroidLaunch requests its page in the official Play Store. The Store can ask you to sign in first. Select the shortcut again after installing. The launcher never installs, purchases or signs in automatically.

Select **Find APK in Play** and choose an APK or split bundle to fill the App ID field. Check the ID and minimum Android API in the prompt. Choose **No** to stay local. Choosing **Yes** asks the separate Google Play profile to open an installed app or its Store listing. The lookup uses only the ID. It never sends or installs the selected APK. The listing may have a different publisher, signature or version. Verify the publisher before installing.

The local reader accepts binary Android manifests, split directories containing base.apk and common ZIP, XAPK, APKM and APKS layouts. It reads stored or deflated entries without extracting files. Encrypted archives, ZIP64, ambiguous base files and some streamed bundles are unsupported. The reader caps the central directory at 64 MiB, the manifest at 4 MiB and the inner APK scan at 128 MiB. For unsupported bundles, choose an individual base APK or enter the ID manually.

From a command line, use `--inspect-apk PATH` with redirected output to read the package ID and minimum API separated by a space. A zero API means unknown. Exit code 1 indicates a read error. This command starts no Android processes. Use `--play-apk PATH` or `--play-light-apk PATH` to explicitly request the same ID in the separate profile without a confirmation dialog.

Enter Google account information only in Google's own Android screen. Apps and sign-in state stay in the desktop device, separate from TinyDroid and the live browser view. Closing the emulator preserves local data. The launcher does not read the sign-in fields. On the signed-out test image, the Google sign-in shortcut reached the official Google account screen. Authentication and game progress sync still require the account holder. A Google account in Play Store does not guarantee Play Games authentication or video playback. Apps may require supported hardware, a particular region or a certified device.

For a fresh machine, set `ANDROID_HOME` to an Android SDK with the emulator, platform tools, current command-line tools, a working JDK, hardware virtualization and the API 36 Google Play x86_64 system image installed through SDK Manager under the applicable terms. Run `.\Setup-Play.ps1` once in PowerShell. The script creates `DroidLaunch_Desktop_36` under your Windows profile and refuses to overwrite an existing device. Run `DroidLaunch.exe --check-play` to check the profile and image configuration without starting the device. Exit code 0 indicates a match.

The emulator requires internet access for Google Play and uses two virtual CPUs. The emulator also uses host memory. It reserves emulator port 5588 and verifies the device name before starting the Store. Audio starts off. Pass `--play --sound` for playback at startup. Reopening an existing emulator preserves its sound setting. Microphone and cameras are disabled in the generated profile.

The memory setting is for the guest. The Windows process also needs memory for graphics, virtualization and other work. In a Windows x64 development test using the same clean API 36 profile with software rendering, the standard and light processes peaked at 3748 and 3285 MiB respectively through the first 73 seconds of startup and Store access. The lighter setting took more CPU time in that sample. The 1536 MiB trial caused considerably higher CPU use, so it is not a preset. These single runs do not predict a specific application's performance. Use Standard if a game or app is closed under memory pressure.

Fossify Calculator and Markor opened in the isolated test profile. With Clash of Clans absent, the Play Store opened and the Google sign-in flow reached the email form. Account authentication, OTP, purchases and individual game compatibility are unverified. Apps can require specific hardware, certification or a supported device. **Clash of Clans on PC (web)** opens the [Google Play Games listing](https://play.google.com/pc-store/games/details?id=com.supercell.clashofclans&sredirect=1) for the Windows version in your browser. It does not install the game.

## Shortcuts

Select **Local games at 30 fps** or use `--eco-games` to cap the local Android frame scheduler for detected games at 30 fps. A lower configured rate stays in effect. This keeps normal heap reclamation enabled. Leave it unchecked for the default game settings. The option does not change phone mirroring, the separate Google Play emulator, or apps classified as non-games. An explicit game mode setting in Android overrides the automatic choice.

```text
DroidLaunch.exe --eco-games "C:\Games\example.apk"
DroidLaunch.exe "C:\Videos\example.mp4"
DroidLaunch.exe --import "C:\Videos\example.mp4"
DroidLaunch.exe --mx --net
DroidLaunch.exe --mx --net --sound
DroidLaunch.exe --window --android11 --home
DroidLaunch.exe --tapo-local --net
DroidLaunch.exe --tapo-pc
DroidLaunch.exe --phone tapo
DroidLaunch.exe --google-sign-in
DroidLaunch.exe --google-sign-in-light
DroidLaunch.exe --games-profile
DroidLaunch.exe --play-app com.amazon.avod.thirdpartyclient
DroidLaunch.exe --play-light-app org.fossify.math
DroidLaunch.exe --play-light
DroidLaunch.exe --play
DroidLaunch.exe --live --net
DroidLaunch.exe --end-view
```

The optional live test opens only the Android display at http://127.0.0.1:18372/ on the laptop. Open the page after starting the viewer. It is interactive and allows one viewer at a time. It always disables audio. Use **Suspend** to stop the guest while retaining the current frame and **Resume** to continue. The guest also sleeps while the browser reports a hidden tab or the viewer disconnects. The next connection takes over the display. Use only on a trusted machine. Stop it with `--end-view` before leaving the laptop. No network forwarding is required. Keep private accounts and sensitive files out of this experimental runtime.
