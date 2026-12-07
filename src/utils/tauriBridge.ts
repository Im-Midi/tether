import { NetworkMode } from '../types/mesh';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__);
}

export async function syncNetworkModeToCore(_mode: NetworkMode): Promise<void> {
  // Handled directly via native Tauri IPC in liveEngine.ts (tether_set_mode)
}

export async function handleWindowAction(action: 'minimize' | 'maximize' | 'close'): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    const win = getCurrentWindow();
    if (action === 'minimize') await win.minimize();
    if (action === 'maximize') await win.toggleMaximize();
    if (action === 'close') await win.close();
  } catch {
    // Graceful no-op on mobile or non-desktop platforms
  }
}
