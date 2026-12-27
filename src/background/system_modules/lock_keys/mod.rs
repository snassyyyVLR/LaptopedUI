mod application;
mod domain;

use std::sync::Once;

use seelen_core::{handlers::SeelenEvent, system_state::LockKeysState};

use crate::app::emit_to_webviews;

pub use self::application::LockKeysManager;
use self::domain::LockKeysEvent;

/// Manager instance, bridging its events to the webviews on first access.
fn get_manager() -> &'static LockKeysManager {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        LockKeysManager::subscribe(|event| match event {
            LockKeysEvent::Changed(state) => {
                emit_to_webviews(SeelenEvent::LockKeysChanged, state);
            }
        });
    });
    LockKeysManager::instance()
}

/// Starts the lock-keys watcher at app startup.
pub fn start() {
    let _ = get_manager();
}

impl crate::tauri_handlers::Handlers {
    pub fn get_lock_keys() -> LockKeysState {
        get_manager().get_state()
    }
}
