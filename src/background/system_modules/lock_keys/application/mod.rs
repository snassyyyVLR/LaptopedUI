#[cfg(windows)]
mod windows;

use std::sync::LazyLock;

use seelen_core::system_state::LockKeysState;

use crate::{
    error::{Result, ResultLogExt},
    event_manager,
};

use super::domain::{LockKeysEvent, LockKeysSystem};

#[cfg(windows)]
type Platform = windows::WindowsLockKeys;

pub struct LockKeysManager {
    platform: Platform,
}

event_manager!(LockKeysManager, LockKeysEvent);

impl LockKeysManager {
    pub fn instance() -> &'static Self {
        static MANAGER: LazyLock<LockKeysManager> = LazyLock::new(|| {
            let mut m = LockKeysManager::create();
            m.init().log_error();
            m
        });
        &MANAGER
    }

    fn create() -> Self {
        Self {
            platform: Platform::create(),
        }
    }

    fn init(&mut self) -> Result<()> {
        self.platform.init(Self::send)
    }

    pub fn get_state(&self) -> LockKeysState {
        self.platform.get_state()
    }
}
