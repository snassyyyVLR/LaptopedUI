use serde::{Deserialize, Serialize};

/// Connection state of the shell's bridge to the LaptopedWM control channel (`\\.\pipe\LaptopedWM.control`).
///
/// LaptopedUI is a shell overlay on top of the stock explorer.exe shell and LaptopedWM is an optional
/// companion: when it is not running the shell falls back to its own surfaces.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LaptopedWmStatus {
    /// Whether the shell holds an open subscription to the LaptopedWM control channel.
    pub connected: bool,
    /// Named pipe endpoint used to reach the running LaptopedWM instance.
    pub endpoint: String,
}

/// A message pushed by LaptopedWM over the control channel subscription.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LaptopedWmMessage {
    /// Protocol event name, e.g. `overview.opened`, `overview.closed`, `window.focused`,
    /// `windows.changed` or `workspace.changed`.
    pub event: String,
    /// Raw payload of the event, as sent by LaptopedWM.
    pub data: serde_json::Value,
}
