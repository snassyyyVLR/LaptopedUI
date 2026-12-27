<script lang="ts">
  import { SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
  import { onMount } from "svelte";
  import { debounce } from "lodash";
  import Toolbar from "./components/Toolbar.svelte";
  import { focused, widgetStatuses, windowsState } from "./state/windows.svelte.ts";
  import { settingsState } from "./state/settings.svelte.ts";

  const startMenuExes = ["SearchHost.exe", "StartMenuExperienceHost.exe"];

  const topWindowIsFullscreen = $derived(windowsState.topInteractableWindow?.isFullscreen);

  const focusedIsAppsMenu = $derived(
    startMenuExes.some((program) => (focused.value?.exe || "").endsWith(program)) ||
      widgetStatuses.value.some(
        (w) => w.widgetId === "@seelen/apps-menu" && w.webviewWindowId === focused.value?.id,
      ),
  );

  let overviewOpen = $state(false);
  subscribe(SeelenEvent.LaptopedWmMessage, ({ payload }) => {
    const data = payload.data as { persistent?: unknown } | null;
    if (payload.event === "overview.opened") {
      // LaptopedWM's always-open desktop mode keeps its canvas open permanently and carves the
      // top bar strip out of its own region: never hide the toolbar for a persistent overview.
      overviewOpen = data?.persistent !== true;
    } else if (payload.event === "overview.closed" || payload.event === "window.focused") {
      overviewOpen = false;
    }
  });

  // A lost `overview.closed` (LaptopedWM restarted/crashed while the overview was open) must
  // never leave the toolbar hidden: reset on bridge disconnect, and re-show once it reconnects.
  subscribe(SeelenEvent.LaptopedWmStatusChanged, ({ payload }) => {
    if (!payload.connected) {
      overviewOpen = false;
    }
  });

  const showWidget = $derived((!topWindowIsFullscreen || focusedIsAppsMenu) && !overviewOpen);
  const setWidgetVisibility = debounce((value: boolean) => {
    if (value) {
      Widget.self.show();
    } else {
      Widget.self.hide();
    }
  }, 100);

  $effect(() => {
    if (settingsState.isReady) {
      setWidgetVisibility(showWidget);
    }
  });

  onMount(() => {
    Widget.self.ready({ show: false }).then(() => {
      settingsState.isReady = true;
    });
  });
</script>

<Toolbar />
