mod application;
mod domain;

use std::sync::Once;

use seelen_core::{
    handlers::SeelenEvent,
    system_state::{LaptopedWmMessage, LaptopedWmStatus},
};
use serde_json::Value;

use crate::{app::emit_to_webviews, error::Result};

pub use self::application::LaptopedWmManager;
use self::domain::LaptopedWmEvent;

/// Manager instance, bridging its events to the webviews on first access.
fn get_manager() -> &'static LaptopedWmManager {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        LaptopedWmManager::subscribe(|event| match event {
            LaptopedWmEvent::ConnectionChanged { connected } => {
                if connected {
                    log::info!("LaptopedWM control channel connected");
                } else {
                    log::info!("LaptopedWM control channel disconnected, using built-in surfaces");
                }
                emit_to_webviews(SeelenEvent::LaptopedWmStatusChanged, current_status());
            }
            LaptopedWmEvent::Message { event, data } => {
                emit_to_webviews(
                    SeelenEvent::LaptopedWmMessage,
                    LaptopedWmMessage { event, data },
                );
            }
        });
    });
    LaptopedWmManager::instance()
}

/// Starts the bridge (subscription connection + event fan-out) at app startup.
pub fn start() {
    let _ = get_manager();
}

fn current_status() -> LaptopedWmStatus {
    LaptopedWmManager::instance().status()
}

/// Builds the wire command from the `cmd` name and an optional JSON object of extra fields.
fn build_command(command: &str, payload: Option<Value>) -> Result<Value> {
    let mut object = match payload {
        Some(Value::Object(map)) => map,
        Some(_) => return Err("LaptopedWM command payload must be a JSON object".into()),
        None => serde_json::Map::new(),
    };
    object.insert("cmd".to_owned(), Value::String(command.to_owned()));
    Ok(Value::Object(object))
}

impl crate::tauri_handlers::Handlers {
    pub fn get_laptoped_wm_status() -> LaptopedWmStatus {
        get_manager().status()
    }

    /// Generic control-channel escape hatch: `command` is the protocol `cmd` name and `payload`
    /// its extra fields. No-op from the shell's point of view when LaptopedWM is not running.
    pub fn laptoped_wm_send_command(command: String, payload: Option<Value>) -> Result<Value> {
        get_manager().request(build_command(&command, payload)?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::build_command;

    #[test]
    fn merges_command_name_into_payload() {
        let command = build_command("switch-workspace", Some(json!({ "id": "ws1" }))).unwrap();
        assert_eq!(command, json!({ "cmd": "switch-workspace", "id": "ws1" }));

        let command = build_command("toggle-overview", None).unwrap();
        assert_eq!(command, json!({ "cmd": "toggle-overview" }));
    }

    #[test]
    fn rejects_non_object_payload() {
        assert!(build_command("ping", Some(json!("ws1"))).is_err());
    }
}
