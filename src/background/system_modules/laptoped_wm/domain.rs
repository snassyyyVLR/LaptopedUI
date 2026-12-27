use serde_json::Value;

use crate::error::Result;

/// OS contract of the LaptopedWM control-channel bridge.
///
/// LaptopedWM is an optional companion process that owns the window switcher/overview and the
/// real Win32 window state (tracking, z-order, per-workspace cloaking). The shell talks to it
/// over the named pipe `\\.\pipe\LaptopedWM.control` using newline-delimited JSON. When the
/// companion is not running the bridge stays disconnected and the shell keeps working with its
/// own surfaces.
pub trait LaptopedWmSystem: Sized + Send + Sync {
    /// Builds the native struct. Never fails: no OS calls here, resources are acquired in `init`.
    fn create() -> Self;

    /// Starts the background subscription to the control channel. Reports connection changes and
    /// pushed events through `on_event`. Called once; the subscription lives as long as `self`.
    fn init<F>(&mut self, on_event: F) -> Result<()>
    where
        F: Fn(LaptopedWmEvent) + Send + Sync + 'static;

    /// Whether the subscription connection is currently open.
    fn is_connected(&self) -> bool;

    /// Named pipe endpoint of the control channel.
    fn endpoint(&self) -> String;

    /// Sends one command object (must contain the `cmd` field) on its own connection and returns
    /// the reply object sent by LaptopedWM.
    fn request(&self, command: Value) -> Result<Value>;

    /// Watches the keyboard until the user releases Alt, then sends `confirm-overview`. Used to
    /// commit a persistent-mode overview opened by a shell shortcut (e.g. Alt+Ctrl+Tab).
    fn arm_alt_release_confirm(&self);
}

#[derive(Debug, Clone)]
pub enum LaptopedWmEvent {
    /// The subscription connection was opened or lost.
    ConnectionChanged { connected: bool },
    /// A message pushed by LaptopedWM on the subscription connection.
    Message { event: String, data: Value },
}
