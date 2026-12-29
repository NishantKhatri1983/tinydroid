# Android 12L on TinyDroid

This experimental branch adds an API 32 image alongside the upstream API 30 image. Use a fresh storage directory for each. Keep the device offline for tests. This is an early compatibility build with older native libraries and no security update guarantee.

## What runs

The VM loads the Android 12L boot classes and framework resources from Google's AOSP ATD revision 1 image. DEX and resources are architecture independent. The original TinyDroid distribution supplies the ARM64 linker and most native libraries. Use the ARM64 ATD archive for the API 32 ICU shared libraries required by native apps. The optional x86_64 archive only provides the architecture-independent parts. The Conscrypt bytecode comes from API 30 to match its JNI library. The build never copies x86 native code into the guest.

The Rust host handles frame scheduling, display lists, shared graphics surfaces, input channels, font access, time zones and runtime properties. The Java service adapter still implements Android framework interfaces. The unmodified Java build remains available for API 30. The adapter patch applies only to a temporary copy during image generation.

The image builder generates `system/framework/words.arsc` from the matching Android 12L framework. TinyDroid loads this secondary table on demand for system labels in additional languages. It retains the original shared string indices and the second Android 12L resource package. App translations still depend on which language splits the app provides.

## Local build

Use Python 3.11+, Git, a JDK with support for compiling Java 8, Android SDK build tools 36, platform 34 for supplementary public Java types, and Rust. Install `dissect.extfs==3.15` in a local Python environment. Obtain the following AOSP ATD SDK packages through the Android SDK under the applicable SDK terms. Keep the original archives for the builder.

- `system-images;android-32;aosp_atd;arm64-v8a` revision 1 under the separate ARM SDK terms for local development and debugging
- `system-images;android-30;aosp_atd;x86_64` revision 2

Start from a complete TinyDroid 0.11.1 image directory. The builder verifies both archive digests against the SDK repository metadata and requires a new destination. Run from the checkout root. The example uses PowerShell.

```powershell
python tools/dev/api32.py ../arm64-v8a-32_r01.zip ../x86_64-30_r02.zip ../runtime/tinydroid-windows/image "$env:ANDROID_HOME/build-tools/36.0.0/lib/d8.jar" "$env:ANDROID_HOME/platforms/android-34/android.jar" ../image-12l
cargo build --release --locked --no-default-features -p tinydroid
$env:TINYDROID_SYS = (Resolve-Path ../image-12l).Path
cargo test --profile quick --locked --no-default-features -p tinydroid-core --lib -- --test-threads=2
cargo test --profile quick --locked -p tinydroid --test framework -- --ignored
.\target\release\tinydroid.exe --sys ../image-12l --data ../storage-12l --offline --no-adb
```

Use the Windows GNU target with the flags in the repository's Cargo configuration. To test Android 11, set `TINYDROID_SYS` to the original image and repeat the test. The test checks both the activity log and actual pixels below the status bar. It runs one instance at a time.

## Text and image regression checks

The builder extracts ICU 68 transliteration rules from the same SDK image as the main data and locale tables. Regenerate older 12L images so that ICU4J can find its matching resources. The Android 11 image keeps its own ICU 66 files.

Build the suite APK under `tests/suite` with its ARM64 test libraries and use a separate data directory for each framework. Run the following with the corresponding image and test APK paths.

```powershell
$env:TINYDROID_AUDIO = '0'
.\target\release\tinydroid.exe suite.apk --sys ../image-12l --data ../suite-12l --offline --no-adb --prop debug.tes=typeface,bounds,pictures,bitmap,gradient,fonts,letters,lines,shapes --script "suite 20000; mem"
```

Check the individual suite results. The tests cover font weights, system fallback for custom fonts, image regions and stroke antialiasing. On API 32 the image test also opens a second image at an offset and rejects a truncated asset. The letters filter includes transliteration, cursor navigation and complex text layout. On Windows, add `--prop debug.fonts=windows` when using the system Segoe fonts, as in the Windows test runner. The suite then checks the expected Windows behavior for the Arabic lam-alef pair and missing flag and family emoji. Also run without that option to track differences from Android fonts.

The Rust text engine reads ICU format 5 (Android 11) and format 6 (12L) directly from the mapped image. It uses the newer character trie, dictionary threshold and compact state rows on 12L. To check locale changes and ordered broadcasts, repeat the suite command with `--prop "debug.tes=one after the other,device in another place,settings of the device,tones"` in place of the first test filter. The 12L service adapter handles receiver registration and the revised broadcast method including package and permission exclusions. The additional filters cover settings queries with caller attribution, raw app operation modes and whether the guest mixer reports an active music stream. Keep `TINYDROID_AUDIO=0` set during this test. Rebuild the image to pick up the adapter changes.

## Relative mouse movement on Windows

Rebuild both the runtime and API 32 image. Apps can request pointer capture from a focused Android window. Windows raw mouse movement is enabled only for a capture session with Windows focus. Escape, loss of focus or an app release ends that session. Late movement for an old session is ignored. This path does not confine the Windows cursor. Buttons and absolute pointing devices retain the existing touch behavior.

To test, build the suite APK and run the preceding command with `--prop debug.tes=pointer`. The first check requests capture, sends relative movement, verifies the distances and releases the pointer. The second opens a dialog, verifies automatic release and requests capture again. Repeat on Android 11 for compatibility. To include touch and drag tests, use `--prop "debug.tes=pointer,fingers and keys,dragged"`. The 12L adapter forwards the revised instrumentation method through the same robot permission check as Android 11. It does not provide an extra wait for animations. Run `cargo test --profile quick --locked --no-default-features -p tinydroid --bin tinydroid captured_mouse_motion` on Windows to check the raw input queue.

For a debuggable test app that requests capture, the headless log reports `Other("capture 1")` for the first session. Use `relative 1 3 -4` in a script to send a delta, then `wait 100; ungrab 1` to simulate release. Use the newly reported session ID after recapture. A script checks guest delivery. Physical mouse testing also needs a foreground window.

## Windows playback

Set `TINYDROID_FULLSCREEN=1` to start in full screen or `0` for a window. F11 and Alt+Enter toggle the current window. Set `TINYDROID_AUDIO=0` to disable output to the Windows audio device for this launch. Unset variables preserve upstream defaults. For silent audio verification run headless with `--script "wav capture.wav; wait 4000; wav"`. This writes the stereo mix at 48 kHz to disk without opening a playback device.

In a local test the five unchanged MX Quiet v6 splits installed together. A file VIEW intent opened the player, decoded H.264 frames advanced, and an AAC test tone produced nonzero PCM. No APKs, videos, SDK archives or generated images are included here.

### Direct local video on Windows

The Windows host accepts `--video-file "dl-123.mp4=C:\Videos\example.mp4"` alongside an app launch. This exposes a single read-only file as `/storage/emulated/0/Movies/dl-123.mp4` and through the equivalent `/sdcard/Movies` path. Use an unused numeric name and a matching file extension. The binding belongs to the current runtime process. The host strips the option when handing off to another app and releases its file handle on exit. The source path is visible in the local process command line. The containing directory is never shared by this option. Apps can still read the selected content, so use trusted apps and leave networking off for local movies.

Run `cargo test --profile quick --locked --no-default-features -p tinydroid --bin tinydroid one_read_only_movie` on Windows to check seeking, both aliases, collision handling, blocked writes and cleanup. For an end-to-end check, play a local MP4 using DroidLaunch, check that frames advance, close the player and compare the original file hash. Repeat with **Keep a video copy** selected and check for a new byte-identical file in Movies.

## Live viewing and the launcher

The optional [DroidLaunch Windows utility](../droidlaunch/README.md) uses a local, single-viewer session. Set `TINYDROID_AUDIO=0` for silent browser and Windows sessions. If `TINYDROID_VIEW_LEASE` points to a marker file, the server checks at least once per second and flushes guest storage before exiting when the file is removed. Keep this file outside guest storage. Without this environment variable the original server lifecycle applies.

DroidLaunch suspends the silent browser guest when its tab reports that it is hidden, or when its viewer disconnects. Select **Suspend** to stop guest work with the last frame visible. Select **Resume** to continue. This suspends the entire guest, including background app work. Network streams may need to buffer again. The desktop launcher can still close a suspended session. Ordinary servers without a marker, audio-enabled sessions and sessions with ADB or the console keep running as before.

The 12L service adapter includes the extended input-device constructor and connectivity callback signatures. Input channel duplication preserves the pointer from the correct instance-method slot. The rasterizer uses Android's solid ripple drawing path because patterned ripples require a programmable shader.

For a manual regression check, use a fresh device profile with the unchanged five splits, enable networking and open the app's Video tab. During testing the catalog loaded, a free episode played and the seek bar moved to a new scene in landscape. Pressing Back should return to the catalog without a missing keyboard map or an exception while unregistering a network callback. Availability depends on the provider and region. No account was used.

## Android 12L software Keystore

Build the Windows runtime and the API 32 image together. The 12L image uses the framework's Keystore2 providers and Binder interfaces. The Java service adapter shares Conscrypt operations with Android 11. The Windows Rust host uses DPAPI with separate package contexts for records in each app's device-protected data folder. An unavailable storage backend fails the operation. This version of the adapter has no plaintext fallback. Copying the files to another Windows account can make them unreadable.

The adapter reports software security. It supports AES and HMAC generation and import, RSA and EC generation, key lookup, deletion, replacement, and the tested cipher and signature operations. For an encryption-only key, its [Android public-key certificate](https://developer.android.com/reference/android/security/keystore/KeyGenParameterSpec) has an invalid signature and cannot establish trust. StrongBox, hardware attestation, user authentication, cross-app grants, wrapped key import and general certificate management remain unsupported. The runtime shares a process with the app and offers no hardware isolation. Use test accounts and trusted APKs. See [Android Keystore](https://developer.android.com/privacy-and-security/keystore) and [Windows data protection](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata).

Run the integration suite with a dedicated, disposable profile. The tests delete their own app's keys. The persistence phases must run as two separate processes in order with the same data folder.

```powershell
$env:TINYDROID_AUDIO = '0'
$base = @('suite.apk', '--sys', '../image-12l', '--data', '../keys-test', '--offline', '--no-adb')
.\target\release\tinydroid.exe @base --prop debug.tes=keystore --script 'suite 20000; mem'
foreach ($phase in 'write', 'read') {
    .\target\release\tinydroid.exe @base --prop 'debug.tes=key persistence' --prop "debug.key.phase=$phase" --script 'suite 20000; mem'
}
```

Check every test result and the final suite completion line. The Windows host test `package_key_records` also checks a different package, the accounts vault and a damaged record.

## Limits

- The ARM64 userspace and some service implementations are inherited from Android 11. API 32 Keystore2, the game service, complete platform permission metadata, and asynchronous graphics transaction callbacks are incomplete. Keep private accounts and sensitive data out of this build.
- Google Mobile Services are separate from AOSP. Google Play sign-in for existing games requires a supported environment and the game's registered client. A browser login cannot supply a Play Games session for a different application. See [Google's service prerequisites](https://developers.google.com/android/guides/setup) and [GMS licensing](https://www.android.com/gms/).
- An installed package and a drawn activity do not establish playback or login. Test the relevant feature inside each app.
- This repository contains source changes only. Keep generated images, APKs, caches, logs and their license notices local. Review [distribution requirements](building.md#licences) before distributing binaries.
