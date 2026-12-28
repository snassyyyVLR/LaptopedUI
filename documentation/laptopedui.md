# LaptopedUI — fork notes, LaptopedWM integration and roadmap

LaptopedUI is a fork of [Seelen UI](https://github.com/eythaann/seelen-ui) (v2.9.0, AGPL-3.0-or-later). It keeps
LaptopedUI's shell overlay (taskbar/dock, launcher, widgets, wallpapers) and adds:

- a **LaptopedWM bridge** (named-pipe control channel + event stream) so the shell's Alt+Tab/overview is powered by
  LaptopedWM instead of LaptopedUI's built-in task switcher;
- **shader wallpapers** (static GLSL, rendered once per resize);
- a **lock-key OSD** widget (replacement for the OEM KeyDetect overlay);
- a roadmap for an optional **shell-replacement mode**.

Upstream is kept as the `upstream` git remote; all fork work lives on the `laptoped-ui` branch.

## Ownership (one owner per surface)

| Surface                                                                   | Owner                                   | Notes                                                                            |
| ------------------------------------------------------------------------- | --------------------------------------- | -------------------------------------------------------------------------------- |
| Taskbar/dock, launcher, tray, widgets, wallpapers                         | LaptopedUI                              | overlay on top of stock `explorer.exe`                                           |
| Lock-key OSD (Caps/Num/Scroll)                                            | LaptopedUI                              | non-focusable, click-through, top-left                                           |
| Tiling inside the shell (LaptopedUI window manager widget)                | LaptopedUI                              | unchanged from upstream                                                          |
| Alt+Tab / Alt+Shift+Tab                                                   | LaptopedWM                              | WM's own low-level keyboard hook swallows the keys; the shell does not bind them |
| Overview canvas (DWM thumbnails, promoted real window)                    | LaptopedWM                              | top-most, non-layered overlay window                                             |
| Persisted shell shortcut Alt+Ctrl+Tab / Alt+Ctrl+Shift+Tab                | LaptopedUI triggers → LaptopedWM canvas | shell sends `cycle-overview`, commits on Alt release                             |
| Window tracking, geometry/z-order, per-workspace cloaking (`DWMWA_CLOAK`) | LaptopedWM                              | ownership-tracked; never uncloaks Windows'/another owner's cloaks                |
| Windows virtual desktops                                                  | Windows                                 | untouched; neither side cloaks/restores what Windows cloaked                     |

The bridge is **optional**: when LaptopedWM is not running (pipe absent) the shell keeps working and `task-switcher
select-next/previous-task` falls back to LaptopedUI's built-in task switcher.

## Control channel

- Endpoint: `\\.\pipe\LaptopedWM.control` (per-user ACL, the shell runs unelevated at medium IL).
- Framing: newline-delimited JSON (UTF-8, one JSON object per line).
- Request connection: client sends one command object (`"cmd"` required, optional `"id"` echoed back), server replies
  `{"ok":true,"id":...}` or `{"ok":false,"id":...,"error":"..."}`.
- Subscription connection: `{"cmd":"subscribe","events":["overview","windows","workspace"]}` → ack `{"ok":true}` then
  pushed event lines `{"event":"...", ...}`.

Commands used by the shell:

| Command            | Payload                                           | Used for                                             |
| ------------------ | ------------------------------------------------- | ---------------------------------------------------- |
| `ping`, `status`   | —                                                 | diagnostics                                          |
| `open-overview`    | —                                                 | open idle                                            |
| `cycle-overview`   | `direction: "next" \| "previous"`                 | opens if closed, else moves selection (Alt+Ctrl+Tab) |
| `confirm-overview` | —                                                 | activate selection + close (sent on Alt release)     |
| `close-overview`   | —                                                 | cancel-close                                         |
| `toggle-overview`  | —                                                 | open if closed, cancel-close if open                 |
| `list-windows`     | —                                                 | window list                                          |
| `set-workspaces`   | `workspaces:[{id,monitor,name}], active?`         | shell's per-monitor workspace registry               |
| `switch-workspace` | `id`                                              | switch active workspace                              |
| `assign-window`    | `hwnd`, `workspace`                               | assign a window to a workspace                       |
| `set-dock-rect`    | `monitor`, `rect:{left,top,right,bottom} \| null` | reserved dock area in physical pixels                |

Events pushed to the shell: `overview.opened`, `overview.closed` (with `activatedHwnd` when a window was activated),
`window.focused`, `windows.changed`, `workspace.changed` (`{event, active, workspaces}`).

### Shell-side implementation

- `src/background/system_modules/laptoped_wm/` — subscription thread with auto-reconnect (1.5 s), request/reply with a 3
  s timeout, Alt-release watcher (`arm_alt_release_confirm`).
- Tauri commands: `GetLaptopedWmStatus` → `{connected, endpoint}`, `LaptopedWmSendCommand(command, payload?)`.
- Tauri events: `laptoped-wm::status-changed`, `laptoped-wm::message`.
- `src/background/widgets/task_switcher/cli.rs`: `select-next-task` / `select-previous-task` → `cycle-overview` +
  confirm on Alt release when connected, else upstream behaviour.
- `src/static/widgets/task-switcher/metadata.yml`: Alt+Tab / Alt+Shift+Tab bindings removed (LaptopedWM owns them).
- `src/ui/svelte/fancy-toolbar/App.svelte`: dock hides on `overview.opened`, returns on `overview.closed`.
- Window exclusions (requested from LaptopedWM): process images `seelen-ui`, `LaptopedUI`, `slu-service`; every shell
  surface is a Tauri window with `skip_taskbar(true)` (→ `WS_EX_TOOLWINDOW`, no `WS_EX_APPWINDOW`), borderless and
  transparent.

## Shader wallpapers

Two built-in static GLSL wallpapers ship as `WallpaperKind::Shader`:

- `@default/wallpaper-midnight-violet` (`src/static/wallpapers/laptoped-midnight-violet/`)
- `@default/wallpaper-rose-quartz` (`src/static/wallpapers/laptoped-rose-quartz/`)

The shaders are GLSL ES 1.00 (WebGL1) and a pure function of canvas position (`v_coords`, `size`, `u_camera`) — no time
term. `libs/ui/svelte/components/Wallpaper/components/ShaderWallpaper.svelte` therefore bakes them **once per resize**
(no `requestAnimationFrame` loop, `preserveDrawingBuffer:false`, `antialias:false`, `powerPreference:"low-power"`,
backing store capped at ~3840×2160, DPR capped at 2, 150 ms resize debounce, context released on unmount).

For LaptopedWM's infinite canvas the same shaders can be baked per canvas chunk (camera-rigid: `u_camera` appears once,
at full scale) and panned as a texture — no per-frame shader cost while panning.

## Lock-key OSD

- Backend: `src/background/system_modules/lock_keys/` polls `GetKeyState(VK_CAPITAL/VK_NUMLOCK/VK_SCROLL)` every 150 ms
  (toggle-key low bit), emits `lock-keys::changed` (`LockKeysState {capsLock, numLock, scrollLock}`), command
  `GetLockKeys`. No LaptopedWM dependency.
- Widget: `@laptoped/lock-keys-osd` (`src/static/widgets/lock-keys-osd/`, `src/ui/svelte/lock-keys-osd/`): auto-sized
  overlay window, `setIgnoreCursorEvents(true)` (→ click-through), never focused, top-left of the primary monitor (24 px
  margin), chips `CAPS` (solid/accent) and `NUM` / `SCRL` (default skin), shown ~1.8 s after a change.

## Shell-replacement mode (roadmap, not implemented)

Overlay mode stays the default. Shell replacement is an opt-in, reversible install/settings option:

1. Set `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell` to a small `LaptopedShell.exe` launcher
   instead of `explorer.exe`.
2. Launcher logic: increment a crash counter; if LaptopedUI failed to start twice in a row (or the sentinel file
   exists), start `explorer.exe` and reset `Shell` to `explorer.exe`. A CLI `laptoped-ui restore-shell` (and the
   installer/uninstaller) sets `Shell` back to `explorer.exe`. Windows feature updates can rewrite the `Shell` value —
   ship a documented restore command and re-apply prompt.
3. Shell duties LaptopedUI must cover when explorer is not the shell: desktop window/wallpaper host, `Shell_NotifyIcon`
   tray, AppBar/work-area registration per monitor (LaptopedUI already registers an AppBar for the toolbar when hide
   mode is "never"), `SetShellWindow`, launcher (LaptopedUI has one), on-demand `explorer.exe` launch for file browsing,
   and UWP/Start/Search behaviour without explorer.
4. No-explorer caveat: `RegisterShellHookWindow` HSHELL broadcasts come from the shell; with explorer gone LaptopedWM
   relies on its `SetWinEventHook` fallback (already planned on the WM side).

## Base-shell compatibility and test matrix

Both projects must work on top of stock `explorer.exe`; LaptopedUI is an overlay and never writes the Winlogon `Shell`
value in overlay mode (no permanent system changes).

| Scenario                                                  | Expected                                                                                  | Status                |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------- | --------------------- |
| Stock taskbar hidden / LaptopedUI toolbar shown           | LaptopedUI widgets float above stock shell, `Shell_TrayWnd` still alive                   | manual, pending       |
| LaptopedUI disabled/quit                                  | stock taskbar/desktop untouched, no hooks left                                            | manual, pending       |
| Explorer restart (`taskkill /f /im explorer.exe` + start) | LaptopedWM re-enumerates; shell surfaces unaffected; AppBar re-registered                 | manual, pending       |
| LaptopedWM not running                                    | shell works; Alt+Ctrl+Tab falls back to built-in switcher; status event `connected:false` | pending end-to-end    |
| LaptopedWM running                                        | Alt+Tab handled by WM; Alt+Ctrl+Tab → `cycle-overview`; dock hides on `overview.opened`   | pending WM pipe build |
| Shader wallpaper selected                                 | baked once, no ongoing GPU loop, re-bakes on resize                                       | pending launch        |
| Caps/Num Lock toggle                                      | OSD chips top-left ~1.8 s, no focus change, no cursor capture                             | pending launch        |

## Release and status

Releases:

- v2.9.0-laptoped.4 (current):
  - Animated shader wallpapers: both shaders gained a `Uniform float u_time` flow term (2*PI-periodic, u_time=0 is the
    original static field); the shell bakes 10 phases once per resize and crossfades them with compositor-only opacity
    animations (5 s per phase, 50 s loop, one bake per phase, no rAF, no per-frame shader). Frozen while the wallpaper
    is paused (Seelen performance mode / coverage threshold); the React settings preview stays static.
  - Single-owner handshake with LaptopedWM's always-open desktop canvas: the shell queries `status` on bridge connect
    (and on mount), yields the matching shader completely while LaptopedWM reports it as `background.id` (no WebGL, no
    bake), and resumes on `desktop.background` null / `overview.closed` / disconnect.
  - Persistent overview (`overview.opened` with `persistent: true`) no longer hides the toolbar; toolbar resets overview
    state on `window.focused` and on bridge disconnect.
  - Multi-monitor groundwork: `PhysicalMonitor.device_name` (`\\.\DISPLAY1`) exposed to the UI; the dock reports
    `set-dock-rect` per monitor (physical px, `rect: null` when autohide/hidden); the OSD appears on the focused
    window's monitor; every widget surface raises to topmost on show (settings/dialogs/menus open above the canvas).
  - OSD below the top bar, raised to topmost, touchpad chip.
- v2.9.0-laptoped.3: OSD position/topmost/touchpad chip, toolbar overview-state safety.
- v2.9.0-laptoped.2: shader wallpapers render, lock-key OSD deploys.
- v2.9.0-laptoped.1: first release.

Verified:

- `libs/core` bindings regenerate (111 tests pass), `npm run type-check` (0 errors), `cargo check`, `npm run build:ui`.
- `npx tauri build` produces the NSIS installer (built with `CARGO_PROFILE_RELEASE_LTO=false`,
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` and the `sluhk` hook DLL built with `cargo build --release -p sluhk`).
- Installed release builds launch on Windows 11 (10.0.26200) past the integrity check (unsigned-build placeholder
  signature: minisign check skipped, SHA256SUMS still verified).
- Shell owns the shader (LaptopedWM stopped): desktop shows the flowing Rose Quartz field; two screen captures 6 s apart
  differ (phase crossfade running). LaptopedWM running with `background.id` = rose-quartz: the shell's wallpaper layer
  goes black/empty (yielded), so the shader is drawn once.

Not verified yet / pending:

- Visual check of dock hiding during a non-persistent `overview.opened`.
- Touchpad chip follows the Windows precision-touchpad state; a vendor-only Fn touchpad key would need another source.
- Multi-monitor run on real hardware (device names, per-monitor OSD/dock-rect are implemented; only single-monitor
  tested).
- LaptopedWM mirroring the animated shader flow in its canvas (contract sent to the WM agent).
- Shell-replacement mode (roadmap above).
- `snassyyyVLR/LaptopedUI-standalone` (old non-fork repo) could not be deleted: the stored GitHub credential lacks the
  `delete_repo` scope.
