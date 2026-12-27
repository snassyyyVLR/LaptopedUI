<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import { type LockKeysState, ZOrder } from "@seelen-ui/lib/types";
  import { monitors } from "libs/ui/svelte/runes/monitors.svelte.ts";

  // Replacement for the OEM KeyDetect OSD: never focusable, never takes the cursor, never
  // centred. Fixed window geometry (physical px); placed below the top bar and raised to the top
  // of the topmost stack on every reveal so it stays above the toolbar and other topmost apps.
  const HOLD_MS = 1800;
  const LEFT = 24;
  const TOP = 56;
  const WIDTH = 320;
  const HEIGHT = 60;

  const widget = Widget.getCurrent();

  let caps = $state(false);
  let num = $state(false);
  let scroll = $state(false);
  let touchpadOn = $state(false);
  let showTouchpad = $state(false);
  let showing = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let last: LockKeysState | null = null;
  let focusedMonitor = $state<string | null>(null);

  subscribe(SeelenEvent.GlobalFocusChanged, ({ payload }) => {
    focusedMonitor = payload.monitor ?? null;
  });

  function raise() {
    return invoke(SeelenCommand.SetSelfZOrder, { zOrder: ZOrder.TopMost });
  }

  async function reveal(state: LockKeysState) {
    const prev = last;
    last = state;

    if (prev) {
      const lockChanged = prev.capsLock !== state.capsLock ||
        prev.numLock !== state.numLock ||
        prev.scrollLock !== state.scrollLock;
      const touchpadChanged = (prev.touchpad ?? null) !== (state.touchpad ?? null);

      if (!lockChanged && !touchpadChanged) {
        return;
      }
      showTouchpad = touchpadChanged && state.touchpad != null;
    } else {
      showTouchpad = false;
    }
    caps = state.capsLock;
    num = state.numLock;
    scroll = state.scrollLock;
    touchpadOn = state.touchpad === true;

    const lockOn = caps || num || scroll;
    if (!lockOn && !showTouchpad) {
      if (showing) {
        showing = false;
      }
      return;
    }

    const monitor = monitors.all.find((m) => m.id === focusedMonitor) ?? monitors.primaryMonitor;
    if (monitor) {
      const left = monitor.rect.left + LEFT;
      const top = monitor.rect.top + TOP;
      await widget.setPosition({ left, top, right: left + WIDTH, bottom: top + HEIGHT });
    }
    await raise();
    showing = true;
    clearTimeout(timer);
    timer = setTimeout(() => (showing = false), HOLD_MS);
  }

  subscribe(SeelenEvent.LockKeysChanged, ({ payload }) => {
    void reveal(payload);
  });

  $effect(() => {
    if (showing) {
      widget.show().then(raise);
    } else {
      widget.hide();
    }
  });

  $effect(() => {
    widget.ready({ show: false });
    invoke(SeelenCommand.GetLockKeys).then((state) => {
      if (!last) {
        last = state;
      }
    });
  });
</script>

{#if showing}
  <div class="osd">
    {#if caps}
      <span class="chip caps">CAPS</span>
    {/if}
    {#if num}
      <span class="chip neutral">NUM</span>
    {/if}
    {#if scroll}
      <span class="chip neutral">SCRL</span>
    {/if}
    {#if showTouchpad}
      <span class="chip" class:neutral={touchpadOn} class:off={!touchpadOn}>
        TOUCHPAD {touchpadOn ? "ON" : "OFF"}
      </span>
    {/if}
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
  }

  .osd {
    display: flex;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    padding: 5px 9px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    line-height: 1;
    white-space: nowrap;
    user-select: none;
  }

  .caps {
    background: var(--system-accent-color, #6d4aff);
    color: var(--slu-std-ui-fg-color, #fff);
  }

  .neutral {
    background: var(--slu-std-bg-light-color, rgba(128, 128, 128, 0.28));
    color: var(--slu-std-fg-color, #fff);
  }

  .off {
    background: var(--slu-std-bg-color, rgba(40, 40, 40, 0.85));
    color: var(--slu-std-fg-muted-color, #bbb);
  }
</style>
