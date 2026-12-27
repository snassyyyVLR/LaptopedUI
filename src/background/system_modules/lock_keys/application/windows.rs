use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use seelen_core::system_state::LockKeysState;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL};

use crate::{
    system_modules::lock_keys::domain::{LockKeysEvent, LockKeysSystem},
    utils::lock_free::TracedMutex,
};

const POLL_INTERVAL: Duration = Duration::from_millis(150);

pub struct WindowsLockKeys {
    state: Arc<TracedMutex<LockKeysState>>,
    stop: Arc<AtomicBool>,
    watcher: Option<thread::JoinHandle<()>>,
}

impl LockKeysSystem for WindowsLockKeys {
    fn create() -> Self {
        Self {
            state: Arc::new(TracedMutex::new(LockKeysState::default())),
            stop: Arc::new(AtomicBool::new(false)),
            watcher: None,
        }
    }

    fn init<F>(&mut self, on_event: F) -> crate::error::Result<()>
    where
        F: Fn(LockKeysEvent) + Send + Sync + 'static,
    {
        let initial = read_state();
        *self.state.lock() = initial;

        let state = self.state.clone();
        let stop = self.stop.clone();
        self.watcher = Some(thread::spawn(move || {
            let mut last = initial;
            while !stop.load(Ordering::SeqCst) {
                thread::sleep(POLL_INTERVAL);
                let current = read_state();
                if current != last {
                    last = current;
                    *state.lock() = current;
                    on_event(LockKeysEvent::Changed(current));
                }
            }
        }));
        Ok(())
    }

    fn get_state(&self) -> LockKeysState {
        *self.state.lock()
    }
}

impl Drop for WindowsLockKeys {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.watcher.take();
    }
}

/// Reads the toggle state of the lock keys. For toggle keys the low-order bit of `GetKeyState`
/// is the global light state, no message pump is required.
fn read_state() -> LockKeysState {
    let is_on = |vk: i32| (unsafe { GetKeyState(vk) } & 1) != 0;
    LockKeysState {
        caps_lock: is_on(VK_CAPITAL.0 as i32),
        num_lock: is_on(VK_NUMLOCK.0 as i32),
        scroll_lock: is_on(VK_SCROLL.0 as i32),
    }
}
