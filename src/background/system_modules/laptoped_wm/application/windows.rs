use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};

use crate::system_modules::laptoped_wm::domain::{LaptopedWmEvent, LaptopedWmSystem};

const ENDPOINT: &str = r"\\.\pipe\LaptopedWM.control";
const SUBSCRIBE_LINE: &str =
    "{\"cmd\":\"subscribe\",\"events\":[\"overview\",\"windows\",\"workspace\"]}\n";
const RECONNECT_DELAY: Duration = Duration::from_millis(1500);
const REQUEST_TIMEOUT: Duration = Duration::from_millis(3000);

/// Guards against spawning several Alt-release watchers while one is pending.
static ALT_CONFIRM_ARMED: AtomicBool = AtomicBool::new(false);

pub struct WindowsLaptopedWm {
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    subscription: Option<thread::JoinHandle<()>>,
}

impl LaptopedWmSystem for WindowsLaptopedWm {
    fn create() -> Self {
        Self {
            connected: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            subscription: None,
        }
    }

    fn init<F>(&mut self, on_event: F) -> crate::error::Result<()>
    where
        F: Fn(LaptopedWmEvent) + Send + Sync + 'static,
    {
        let on_event: Arc<dyn Fn(LaptopedWmEvent) + Send + Sync> = Arc::new(on_event);
        let connected = self.connected.clone();
        let stop = self.stop.clone();
        self.subscription = Some(thread::spawn(move || {
            subscribe_loop(connected, stop, on_event)
        }));
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    fn endpoint(&self) -> String {
        ENDPOINT.to_string()
    }

    fn request(&self, command: Value) -> crate::error::Result<Value> {
        request_pipe(&command)
    }

    fn arm_alt_release_confirm(&self) {
        arm_alt_release_confirm();
    }
}

impl Drop for WindowsLaptopedWm {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // the subscription thread is blocked reading the pipe; let the process teardown reap it
        self.subscription.take();
    }
}

/// Keeps one subscription connection alive, reporting connect/disconnect and pushed events.
fn subscribe_loop(
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    on_event: Arc<dyn Fn(LaptopedWmEvent) + Send + Sync>,
) {
    while !stop.load(Ordering::SeqCst) {
        if let Err(err) = run_subscription(&connected, &on_event) {
            log::debug!("LaptopedWM control channel unavailable: {err}");
        }
        if connected.swap(false, Ordering::SeqCst) {
            on_event(LaptopedWmEvent::ConnectionChanged { connected: false });
        }
        let mut waited = Duration::ZERO;
        while waited < RECONNECT_DELAY {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
            waited += Duration::from_millis(100);
        }
    }
}

fn run_subscription(
    connected: &AtomicBool,
    on_event: &Arc<dyn Fn(LaptopedWmEvent) + Send + Sync>,
) -> crate::error::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open(ENDPOINT)?;
    let mut writer = file.try_clone()?;
    writer.write_all(SUBSCRIBE_LINE.as_bytes())?;
    writer.flush()?;

    connected.store(true, Ordering::SeqCst);
    on_event(LaptopedWmEvent::ConnectionChanged { connected: true });

    let reader = BufReader::new(file);
    for line in reader.lines() {
        let line = line?;
        if let Some((event, data)) = parse_push_line(&line) {
            on_event(LaptopedWmEvent::Message { event, data });
        }
        // the `{"ok":true}` acknowledgement of the subscribe request is ignored
    }
    Ok(())
}

/// Parses one line pushed on the subscription connection. Returns `None` for lines that are not
/// events (subscribe acknowledgement, blank lines).
fn parse_push_line(line: &str) -> Option<(String, Value)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let event = value.get("event")?.as_str()?.to_owned();
    Some((event, value))
}

/// Sends one command on its own connection with a bounded wait so a stuck companion can never
/// block the caller.
fn request_pipe(command: &Value) -> crate::error::Result<Value> {
    let (tx, rx) = mpsc::channel();
    let command = command.clone();
    thread::spawn(move || {
        let _ = tx.send(request_blocking(&command));
    });
    match rx.recv_timeout(REQUEST_TIMEOUT) {
        Ok(result) => result,
        Err(_) => Err("LaptopedWM did not reply in time".into()),
    }
}

fn request_blocking(command: &Value) -> crate::error::Result<Value> {
    let file = OpenOptions::new().read(true).write(true).open(ENDPOINT)?;
    let mut writer = file.try_clone()?;
    let mut payload = serde_json::to_string(command)?;
    payload.push('\n');
    writer.write_all(payload.as_bytes())?;
    writer.flush()?;

    let mut reader = BufReader::new(file);
    let mut response = String::new();
    loop {
        response.clear();
        if reader.read_line(&mut response)? == 0 {
            return Err("LaptopedWM closed the control connection without replying".into());
        }
        let trimmed = response.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(trimmed)?;
        if value.get("ok").is_some() {
            return Ok(value);
        }
        // ignore any non-reply line (e.g. an event pushed while the request was in flight)
    }
}

/// Waits for the user to release Alt, then commits the selection of an overview that the shell
/// opened (persistent Alt+Ctrl+Tab mode). LaptopedWM does not watch modifiers on shell-opened
/// overlays, and the shell's global shortcut service only reports the key press.
fn arm_alt_release_confirm() {
    if ALT_CONFIRM_ARMED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        loop {
            let is_down = (unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } as u16 & 0x8000) != 0;
            if !is_down {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        if let Err(err) = request_pipe(&json!({ "cmd": "confirm-overview" })) {
            log::warn!("LaptopedWM confirm-overview failed: {err}");
        }
        ALT_CONFIRM_ARMED.store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::parse_push_line;

    #[test]
    fn parses_pushed_events_and_ignores_acks() {
        assert!(parse_push_line("").is_none());
        assert!(parse_push_line("{\"ok\":true}").is_none());
        assert!(parse_push_line("not json").is_none());

        let (event, data) = parse_push_line(
            "{\"event\":\"overview.opened\",\"monitor\":\"\\\\\\\\.\\\\DISPLAY1\"}",
        )
        .expect("event line should parse");
        assert_eq!(event, "overview.opened");
        assert_eq!(data["monitor"], "\\\\.\\DISPLAY1");
    }
}
