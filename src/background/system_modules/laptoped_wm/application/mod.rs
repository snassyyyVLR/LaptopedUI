#[cfg(windows)]
mod windows;

use std::sync::LazyLock;

use seelen_core::system_state::LaptopedWmStatus;
use serde_json::Value;

use crate::{
    error::{Result, ResultLogExt},
    event_manager,
};

use super::domain::{LaptopedWmEvent, LaptopedWmSystem};

#[cfg(windows)]
type Platform = windows::WindowsLaptopedWm;

pub struct LaptopedWmManager {
    platform: Platform,
}

event_manager!(LaptopedWmManager, LaptopedWmEvent);

impl LaptopedWmManager {
    pub fn instance() -> &'static Self {
        static MANAGER: LazyLock<LaptopedWmManager> = LazyLock::new(|| {
            let mut m = LaptopedWmManager::create();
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

    pub fn status(&self) -> LaptopedWmStatus {
        LaptopedWmStatus {
            connected: self.platform.is_connected(),
            endpoint: self.platform.endpoint(),
        }
    }

    pub fn request(&self, command: Value) -> Result<Value> {
        self.platform.request(command)
    }

    pub fn arm_alt_release_confirm(&self) {
        self.platform.arm_alt_release_confirm();
    }
}
