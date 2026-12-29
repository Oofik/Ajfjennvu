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
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-apk2 --locked --version 1.7.0
cargo apk2 build -p cw-client --lib
```

The CI workflow builds the optimized Cargo `release` profile (maximum optimization,
thin LTO and one codegen unit), signs the test APK with a temporary per-run key, and
uploads it as the `cubeworldalpha-android-apk` workflow artifact. The custom
`android/AndroidManifest.xml` declares `android:appCategory="game"` so Android and OEM
game services can classify the package as a game. Because the CI signing key is
intentionally temporary, a newer CI artifact may require uninstalling an older
CI-signed copy before installing it.

On Samsung devices, sideloaded apps may not be auto-added to Gaming Hub. When Cube World
Alpha is missing, open **Gaming Hub → My games → ⋮ → Add games** and add it manually.

## Game data

The application deliberately does not bundle proprietary game files. On first launch, when
the required files are not already installed, Android opens its system file picker using
the file-import action. Select **Updated Cube World Alpha.zip** from Downloads. The picker
does not filter by file MIME type because some file providers mislabel ZIP archives; the
importer validates the ZIP contents after selection. The app extracts the archive into its
app-specific storage and starts the game automatically; do not extract the ZIP first.

The importer checks for `start.plx`, `gui.plx`, `cursor.plx`, `data1.db`, and `data3.db`
and accepts the archive's optional outer folder. Windows `.exe` and `.dll` files are skipped
because they are not used on Android. ZIP paths are checked before extraction, and extraction
is limited to 256 MB. No root access, ADB, Termux, or manual access to `Android/data` is required.

## Touch controls

- In menus and inventory screens, tap to move the pointer and select.
- In the world, use the white translucent virtual joystick on the lower-left to move.
- Drag the open area on the right to rotate the camera.
- Tap the large attack control; the five smaller controls are dodge, potion/quick item,
  and skills 1, 2 and 3. Their artwork reuses the original game GUI icons.
- Physical gamepad discovery is not enabled on Android because the current `gilrs`
  dependency does not implement Android input; touchscreen controls are the supported
  input path for now.

## Current limitations

This is a port-in-progress, not a verified release. The Android ZIP-import flow and APK
packaging are implemented at source level, but the importer still needs real-device testing.
A successful CI build does not prove that the Samsung file picker, copy operation, GPU
initialization, or rendering works on hardware. Performance, audio output, pause/resume
behavior, and all touch interactions also need device testing.

The project remains under its existing PolyForm Noncommercial License. This Android port
does not change that license.
