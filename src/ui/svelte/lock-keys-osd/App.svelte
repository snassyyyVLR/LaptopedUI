<script lang="ts">
  import { SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import { Alignment, type LockKeysState } from "@seelen-ui/lib/types";
  import { monitors } from "libs/ui/svelte/runes/monitors.svelte.ts";

  // replacement for the OEM KeyDetect OSD: never focusable, never takes the cursor, never centred.
  const HOLD_MS = 1800;
  const MARGIN = 24;

  const widget = Widget.getCurrent();

  let caps = $state(false);
  let num = $state(false);
  let scroll = $state(false);
  let showing = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function reveal(state: LockKeysState) {
    caps = state.capsLock;
    num = state.numLock;
    scroll = state.scrollLock;
    if (!caps && !num && !scroll) {
      return;
    }
    showing = true;
    clearTimeout(timer);
    timer = setTimeout(() => (showing = false), HOLD_MS);
  }

  subscribe(SeelenEvent.LockKeysChanged, ({ payload }) => reveal(payload));

  $effect(() => {
    if (!showing) {
      widget.hide();
      return;
    }
    const monitor = monitors.primaryMonitor;
    const positioned = monitor
      ? widget.adjustAndSetPosition(
        monitor.rect.left + MARGIN,
        monitor.rect.top + MARGIN,
        Alignment.Start,
        Alignment.Start,
      )
      : Promise.resolve();
    let cancelled = false;
    positioned.then(() => {
      if (!cancelled) {
        widget.show();
      }
    });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    widget.ready({ show: false });
  });
</script>

{#if showing}
  <div class="osd">
    {#if caps}
      <span class="chip" data-skin="solid">CAPS</span>
    {/if}
    {#if num}
      <span class="chip" data-skin="default">NUM</span>
    {/if}
    {#if scroll}
      <span class="chip" data-skin="default">SCRL</span>
    {/if}
  </div>
{/if}

<style>
  .osd {
    display: flex;
    gap: 6px;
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
    user-select: none;
  }
</style>
