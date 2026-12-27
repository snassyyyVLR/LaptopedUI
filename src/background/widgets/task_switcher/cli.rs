pub use slu_ipc::commands::TaskSwitcherClient;
use slu_ipc::commands::TaskSwitcherCommand;

use seelen_core::resource::WidgetTriggerPayload;
use serde_json::json;

use crate::{
    error::Result, system_modules::laptoped_wm::LaptopedWmManager, tauri_handlers::Handlers,
};

pub fn process(cmd: TaskSwitcherClient) -> Result<()> {
    if route_to_laptoped_wm(&cmd)? {
        return Ok(());
    }
    trigger_builtin_switcher(cmd)
}

/// Routes the switcher triggers to the LaptopedWM overview when the companion is reachable.
/// Returns `false` when it is not, so the built-in switcher remains available as a fallback.
fn route_to_laptoped_wm(cmd: &TaskSwitcherClient) -> Result<bool> {
    let manager = LaptopedWmManager::instance();
    if !manager.status().connected {
        return Ok(false);
    }

    let direction = match &cmd.command {
        TaskSwitcherCommand::SelectNextTask { .. } => "next",
        TaskSwitcherCommand::SelectPreviousTask { .. } => "previous",
    };
    let command = json!({ "cmd": "cycle-overview", "direction": direction });
    if let Err(err) = manager.request(command) {
        log::warn!("LaptopedWM cycle-overview failed, falling back to built-in switcher: {err}");
        return Ok(false);
    }

    // The overview opened by a shell shortcut is committed when Alt is released: LaptopedWM does
    // not watch modifiers for shell-opened overlays. (Physical Alt+Tab is owned by LaptopedWM's
    // own keyboard hook and never reaches this path.)
    manager.arm_alt_release_confirm();
    Ok(true)
}

fn trigger_builtin_switcher(cmd: TaskSwitcherClient) -> Result<()> {
    match cmd.command {
        TaskSwitcherCommand::SelectNextTask { auto_confirm } => {
            let mut args = WidgetTriggerPayload::new("@seelen/task-switcher".into());
            args.add_custom_arg("direction", "next");
            args.add_custom_arg("autoConfirm", auto_confirm);
            Handlers::trigger_widget(args)?;
        }
        TaskSwitcherCommand::SelectPreviousTask { auto_confirm } => {
            let mut args = WidgetTriggerPayload::new("@seelen/task-switcher".into());
            args.add_custom_arg("direction", "previous");
            args.add_custom_arg("autoConfirm", auto_confirm);
            Handlers::trigger_widget(args)?;
        }
    }
    Ok(())
}
