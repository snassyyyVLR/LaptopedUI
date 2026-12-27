use seelen_core::system_state::LockKeysState;

use crate::error::Result;

/// OS contract of the keyboard lock keys (Caps Lock, Num Lock, Scroll Lock) watcher.
pub trait LockKeysSystem: Sized + Send + Sync {
    /// Builds the native struct. Never fails: no OS calls here, resources are acquired in `init`.
    fn create() -> Self;

    /// Acquires the OS resources and starts polling the lock keys, reporting changes through
    /// `on_event`. Called once; the watcher lives as long as `self`.
    fn init<F>(&mut self, on_event: F) -> Result<()>
    where
        F: Fn(LockKeysEvent) + Send + Sync + 'static;

    /// Last observed lock keys state.
    fn get_state(&self) -> LockKeysState;
}

#[derive(Debug, Clone)]
pub enum LockKeysEvent {
    Changed(LockKeysState),
}
