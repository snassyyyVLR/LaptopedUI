use serde::{Deserialize, Serialize};

/// State of the keyboard lock keys (Caps Lock, Num Lock, Scroll Lock) and the touchpad.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LockKeysState {
    pub caps_lock: bool,
    pub num_lock: bool,
    pub scroll_lock: bool,
    /// Windows precision-touchpad enabled state, `None` on devices without one.
    pub touchpad: Option<bool>,
}
