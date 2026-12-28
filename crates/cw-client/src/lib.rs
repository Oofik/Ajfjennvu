//! Library entry point used by the Android NativeActivity build.
mod app;
mod assets;
mod audio;
mod controller;
#[cfg(feature = "debug-overlay")]
mod debug_overlay;
mod input;
mod interact;
mod landscape;
mod map_screen;
mod names;
mod net;
mod options;
mod particles;
mod persist;
mod player;
mod profile;
mod prompts;
mod received;
mod save_writer;
mod scene;
mod singleplayer;
mod threads;
mod ui;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod mobile_hud;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let error_app = app.clone();
    if let Err(error) = android::run(app) {
        eprintln!("Cube World Alpha: {error}");
        android::show_startup_error(&error_app, error);
    }
}
