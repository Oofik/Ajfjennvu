# Android port (experimental)

This branch adds an Android NativeActivity entry point for the Rust client. The target is
64-bit ARM Android using winit 0.30 and wgpu's Vulkan/OpenGL ES backends.

## Requirements

- Android 10 (API 29) or newer.
- ARM64 Android device with Vulkan or a supported OpenGL ES backend.
- Rust stable with the `aarch64-linux-android` target.
- Android SDK Platform 30 and Build-Tools 30.0.3.
- Android NDK 27.2.12479018.
- Java/keytool for APK signing.
- A legally obtained copy of the Cube World Alpha build from July 23, 2013.

Android Studio is the easiest way to install the SDK components. In **Tools → SDK Manager**,
install Android SDK Platform 30, Android SDK Build-Tools 30.0.3, Android SDK Platform-Tools,
and NDK (Side by side) 27.2.12479018. The Android SDK's command-line tools can also install
these packages using `sdkmanager`.

Set `ANDROID_HOME` to your Android SDK folder and `ANDROID_NDK_HOME` to the installed NDK
folder (the SDK folder's `ndk/27.2.12479018` subdirectory).

## Build an APK

Clone this branch and build a **debug-signed APK** (no personal release keystore is needed):

```sh
git clone --branch android-port https://github.com/Oofik/Ajfjennvu.git
cd Ajfjennvu
rustup target add aarch64-linux-android
cargo install cargo-apk --locked
cargo apk build -p cw-client
```

The default development profile uses the Android debug keystore; cargo-apk creates it when
it does not exist. The CI workflow strips native debug symbols to keep the APK considerably
smaller while retaining debug-key signing for straightforward sideloading.

The APK is written under Cargo's `target` directory. GitHub Actions builds a compact,
debug-signed APK for pushes to the `android-port` branch and uploads it as the
`cubeworldalpha-android-apk` workflow artifact.

## Game data

The application deliberately does not bundle proprietary game files. On first launch it
creates an app-specific external storage directory. Copy the complete contents of your
own Alpha game folder into:

```text
Android/data/com.oofik.cubeworldalpha/files/game/
```

Extract the ZIP (do not just copy the ZIP file) into this directory. The app accepts either
of these layouts:

```text
files/game/start.plx
files/game/data1.db
...
```

or the archive's original outer folder:

```text
files/game/Updated Cube World Alpha/start.plx
files/game/Updated Cube World Alpha/data1.db
...
```

The app searches one directory level below `game` for the expected data files. The Android
port uses the `.plx` files and `.db`/resource files; `Cube.exe`, `Server.exe`, and the
Windows `.dll` files are not run on Android. Restart the app after extracting the archive.
The app reads from this app-specific directory, not from arbitrary shared-storage paths.

## Touch controls

- In menus and inventory screens, tap to move the pointer and select.
- In the world, drag on the left 44% of the screen to move.
- Drag on the right side to rotate the camera.
- Tap on the right side to attack.
- Tap in the upper-right area to use the weapon skill.

The first version uses gesture regions rather than an on-screen button overlay. Physical
gamepad discovery is not enabled on Android because the current `gilrs` dependency does
not implement Android input; touchscreen controls are the supported input path for now.

## Current limitations

This is a port-in-progress, not a verified release. The Android entry point, Vulkan
selection, build packaging, app-specific game-data path, and initial gesture input are
implemented, but a successful CI build and a real-device launch/render test are still
required. Performance, audio output, pause/resume behavior, and all touch interactions
must be tested on hardware before treating the port as complete.

The project remains under its existing PolyForm Noncommercial License. This Android port
does not change that license.
