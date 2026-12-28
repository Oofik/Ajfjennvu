//! Android NativeActivity entrypoint and storage bootstrap.
use winit::event_loop::EventLoop;
use winit::platform::android::{
    activity::AndroidApp,
    EventLoopBuilderExtAndroid,
};

use crate::app::{App, Args};

pub fn run(android_app: AndroidApp) -> Result<(), String> {
    // Use app-specific external storage so the player can copy their own Alpha data
    // into Android/data/com.oofik.cubeworldalpha/files/game over USB or a file manager.
    if let Some(data_dir) = android_app.external_data_path().or_else(|| android_app.internal_data_path()) {
        let game_dir = data_dir.join("game");
        std::fs::create_dir_all(&game_dir)
            .map_err(|e| format!("cannot create game data directory {}: {e}", game_dir.display()))?;
        std::env::set_current_dir(&data_dir)
            .map_err(|e| format!("cannot enter app data directory {}: {e}", data_dir.display()))?;
    }

    let mut builder = EventLoop::builder();
    builder.with_android_app(android_app);
    let event_loop = builder.build().map_err(|e| e.to_string())?;
    let mut app = App::new(Args::default());
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}
