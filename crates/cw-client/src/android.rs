//! Android NativeActivity entrypoint and storage bootstrap.
use std::path::Path;
use std::time::{Duration, Instant};

use jni::{
    jni_sig, jni_str, JavaVM,
    objects::{JObject, JString, JValue},
    refs::Global,
};
use winit::event_loop::EventLoop;
use winit::platform::android::{
    activity::AndroidApp,
    EventLoopBuilderExtAndroid,
};

use crate::app::{App, Args};

const REQUIRED_GAME_FILES: &[&str] = &[
    "start.plx",
    "gui.plx",
    "cursor.plx",
    "data1.db",
    "data3.db",
];

fn has_game_data(dir: &Path) -> bool {
    REQUIRED_GAME_FILES.iter().all(|name| dir.join(name).is_file())
}

fn has_game_data_at_or_one_level_below(dir: &Path) -> bool {
    if has_game_data(dir) {
        return true;
    }
    std::fs::read_dir(dir).ok().is_some_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            entry.file_type().ok().is_some_and(|kind| kind.is_dir())
                && has_game_data(&entry.path())
        })
    })
}

/// Launches Android's Storage Access Framework picker on the UI thread. The Java activity
/// imports the user's selected game ZIP into app-private storage and writes a status file.
fn import_game_zip(android_app: &AndroidApp, data_dir: &Path) -> Result<(), String> {
    let status_path = data_dir.join(".cube-world-import-status");
    let _ = std::fs::remove_file(&status_path);

    let app = android_app.clone();
    let base_dir = data_dir.to_string_lossy().into_owned();
    let java_status_path = status_path.clone();

    android_app.run_on_java_main_thread(Box::new(move || {
        let jvm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as _) };
        let result = jvm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity: jni::sys::jobject = app.activity_as_ptr() as _;
            // SAFETY: AndroidApp owns this global reference for its lifetime.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw_activity)? };
            let path = JString::new(env, &base_dir)?;
            let args = [JValue::Object(&path)];
            env.call_method(
                activity.as_ref(),
                jni_str!("openGameZipPicker"),
                jni_sig!("(Ljava/lang/String;)V"),
                &args,
            )?;
            Ok(())
        });

        if let Err(error) = result {
            let _ = std::fs::write(
                &java_status_path,
                format!("ERROR:Could not open Android's file picker: {error}"),
            );
            eprintln!("Cube World Alpha: failed to launch ZIP picker: {error}");
        }
    }));

    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    loop {
        if status_path.is_file() {
            let status = std::fs::read_to_string(&status_path)
                .map_err(|e| format!("cannot read import status: {e}"))?;
            let _ = std::fs::remove_file(&status_path);
            let status = status.trim();
            if status == "OK" {
                let game_dir = data_dir.join("game");
                if has_game_data(&game_dir) {
                    return Ok(());
                }
                return Err("The import finished, but required Cube World files are missing.".into());
            }
            if status == "CANCELLED" {
                return Err("No game ZIP was selected. Open Cube World Alpha again and select your Cube World Alpha ZIP.".into());
            }
            if let Some(message) = status.strip_prefix("ERROR:") {
                return Err(message.to_string());
            }
            return Err(format!("Unexpected game-data import status: {status}"));
        }
        if Instant::now() >= deadline {
            return Err("The file import did not finish. Reopen Cube World Alpha and try again.".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}


/// Show a fatal Android startup/import error in the Activity rather than silently exiting.
pub(crate) fn show_startup_error(android_app: &AndroidApp, message: String) {
    let app = android_app.clone();
    android_app.run_on_java_main_thread(Box::new(move || {
        let jvm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as _) };
        let result = jvm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity: jni::sys::jobject = app.activity_as_ptr() as _;
            // SAFETY: AndroidApp owns this global reference for its lifetime.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw_activity)? };
            let text = JString::new(env, &message)?;
            let args = [JValue::Object(&text)];
            env.call_method(
                activity.as_ref(),
                jni_str!("showStartupError"),
                jni_sig!("(Ljava/lang/String;)V"),
                &args,
            )?;
            Ok(())
        });
        if let Err(error) = result {
            eprintln!("Cube World Alpha: could not show startup error: {error}");
        }
    }));
}

pub fn run(android_app: AndroidApp) -> Result<(), String> {
    // Use app-specific storage; the Android system file picker imports the user's own archive
    // here, so no ADB, root access, or Android/data file-manager access is needed.
    let data_dir = android_app
        .external_data_path()
        .or_else(|| android_app.internal_data_path())
        .ok_or_else(|| "Android did not provide an app data directory".to_string())?;

    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("cannot create app data directory {}: {e}", data_dir.display()))?;

    let game_dir = data_dir.join("game");
    if !has_game_data_at_or_one_level_below(&game_dir) {
        import_game_zip(&android_app, &data_dir)?;
    }
    std::fs::create_dir_all(&game_dir)
        .map_err(|e| format!("cannot create game data directory {}: {e}", game_dir.display()))?;

    std::env::set_current_dir(&data_dir)
        .map_err(|e| format!("cannot enter app data directory {}: {e}", data_dir.display()))?;

    let mut builder = EventLoop::builder();
    builder.with_android_app(android_app);
    let event_loop = builder.build().map_err(|e| e.to_string())?;
    let mut app = App::new(Args::default());
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    if let Some(error) = app.startup_error.take() {
        return Err(error);
    }
    Ok(())
}
