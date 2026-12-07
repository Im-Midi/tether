import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { DeviceNode, DevicePlatform, FileTransferJob, NetworkMode } from '../types/mesh';
import { isTauriRuntime } from './tauriBridge';

const COORD_STORAGE_KEY = 'tether.coord_server_url';

export interface LiveServiceDto {
  id: string;
  name: string;
  protocol: string;
  remote_port: number;
  local_port: number;
  active: boolean;
}

export interface LivePeerDto {
  id: string;
  group_id: string;
  name: string;
  hostname: string;
  virtual_ip: string;
  magic_dns: string;
  platform: string;
  os_label: string;
  summary: string;
  tags: string[];
  path: string;
  latency_ms: number | null;
  supports_desktop: boolean;
  supports_terminal: boolean;
  nat_type: string;
  endpoint: string;
  peer_pub_key: string;
  cipher: string;
  is_live: boolean;
  services: LiveServiceDto[];
}

export interface LiveTransferDto {
  id: string;
  file_name: string;
  size_label: string;
  target_device_id: string;
  target_device_name: string;
  progress: number;
  speed_label: string;
  blake3_hash: string;
  saved_path?: string;
  status: string;
  via: string;
}

export interface LiveEngineSnapshot {
  local_node_id: string;
  local_name: string;
  local_hostname: string;
  local_virtual_ip: string;
  local_magic_dns: string;
  account_email: string;
  public_key_fingerprint: string;
  private_key_storage: string;
  coord_server_url: string;
  coord_connected: boolean;
  quota_used: number;
  quota_limit: number;
  unlimited: boolean;
  assist_code: string;
  assist_pin: string;
  tun: {
    mode: NetworkMode;
    magic_dns_enabled: boolean;
    virtual_ip: string;
    wintun_dll_present: boolean;
    status_summary: string;
  };
  peers: LivePeerDto[];
  transfers: LiveTransferDto[];
}

export interface LiveTerminalResult {
  stdout: string;
  stderr: string;
  cwd: string;
  exit_code: number;
  via: string;
}

export interface LiveFileResult {
  transfer_id: string;
  verified: boolean;
  actual_blake3: string;
  short_blake3: string;
  saved_path: string;
  speed_label: string;
  via: string;
}

export type LiveWsEvent =
  | {
      event: 'screen_frame';
      peer_id: string;
      seq: number;
      width: number;
      height: number;
      jpeg_b64: string;
      ts_ms: number;
      via: string;
    }
  | { event: 'state_changed' }
  | { event: 'transfer_updated'; transfer: LiveTransferDto };

export function mapPeerDto(p: LivePeerDto): DeviceNode {
  const plat: DevicePlatform =
    p.platform === 'nas' || p.platform === 'macos' || p.platform === 'linux'
      ? p.platform
      : 'windows';
  const path =
    p.path === 'p2p_direct'
      ? 'p2p_direct'
      : p.path === 'derp_relay'
        ? 'derp_relay'
        : 'offline';

  return {
    id: p.id,
    groupId: p.group_id || 'home',
    name: p.name,
    hostname: p.hostname,
    virtualIp: p.virtual_ip,
    magicDns: p.magic_dns,
    platform: plat,
    osLabel: p.os_label,
    summary: p.summary,
    tags: p.tags,
    path,
    latencyMs: p.latency_ms,
    lastSeen: path === 'offline' ? '离线' : '实时在线',
    supportsDesktop: p.supports_desktop,
    supportsTerminal: p.supports_terminal,
    primaryAction: p.supports_desktop ? 'desktop' : 'terminal',
    natType: p.nat_type,
    endpoint: p.endpoint,
    peerPubKey: p.peer_pub_key,
    cipher: p.cipher,
    isLive: true,
    displays: 1,
    services: p.services.map((s) => ({
      id: s.id,
      name: s.name,
      protocol:
        s.protocol === 'https' || s.protocol === 'smb' || s.protocol === 'tcp'
          ? s.protocol
          : 'http',
      remotePort: s.remote_port,
      localPort: s.local_port,
      active: s.active,
    })),
  };
}

export function mapTransferDto(t: LiveTransferDto): FileTransferJob {
  return {
    id: t.id,
    fileName: t.file_name,
    sizeLabel: t.size_label,
    targetDeviceId: t.target_device_id,
    targetDeviceName: t.target_device_name,
    progress: t.progress,
    speedLabel: t.speed_label,
    blake3Hash: t.blake3_hash,
    savedPath: t.saved_path,
    status: t.status === 'verified' ? 'verified' : 'transferring',
    via: t.via === '加密盲中继' ? '加密盲中继' : 'P2P 直连',
  };
}

let restoredCoordApplied = false;

export async function fetchLiveSnapshot(): Promise<LiveEngineSnapshot | null> {
  if (!isTauriRuntime()) return null;
  try {
    if (!restoredCoordApplied) {
      restoredCoordApplied = true;
      const saved = window.localStorage?.getItem(COORD_STORAGE_KEY);
      if (saved && saved.trim()) {
        await invoke('tether_set_coord_url', { coordUrl: saved.trim() }).catch(() => {});
      }
    }
    return await invoke<LiveEngineSnapshot>('tether_get_state');
  } catch {
    return null;
  }
}

export async function setLiveNetworkMode(mode: NetworkMode): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    await invoke('tether_set_mode', { mode });
    return true;
  } catch {
    return false;
  }
}

export async function setLiveMagicDns(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    await invoke('tether_set_dns', { enabled });
    return true;
  } catch {
    return false;
  }
}

export async function upgradeLivePeerDirect(peerId: string): Promise<number | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<number>('tether_peer_upgrade', { peerId });
  } catch {
    return null;
  }
}

export async function execLiveTerminal(
  peerId: string,
  sessionId: string,
  command: string,
): Promise<LiveTerminalResult> {
  return await invoke<LiveTerminalResult>('tether_terminal_exec', {
    peerId,
    sessionId,
    command,
  });
}

export async function startLiveScreen(
  peerId: string,
  quality: 'smooth' | 'lossless',
  fps = 10,
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    await invoke('tether_screen_start', { peerId, quality, fps });
    return true;
  } catch {
    return false;
  }
}

export async function stopLiveScreen(peerId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('tether_screen_stop', { peerId }).catch(() => {});
}

export async function sendLiveScreenInput(
  peerId: string,
  kind: 'move' | 'click',
  xNorm: number,
  yNorm: number,
  button?: 'left' | 'right',
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('tether_screen_input', {
    peerId,
    kind,
    xNorm,
    yNorm,
    button: button ?? null,
    key: null,
  }).catch(() => {});
}

export async function sendLiveEncryptedFile(
  peerId: string,
  fileName: string,
  bytes: Uint8Array,
): Promise<LiveFileResult> {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  const dataB64 = btoa(binary);
  return await invoke<LiveFileResult>('tether_files_send', {
    peerId,
    fileName,
    dataB64,
  });
}

export async function toggleLivePortTunnel(
  peerId: string,
  serviceId: string,
  remotePort: number,
  localPort: number,
): Promise<{ ok: boolean; active: boolean }> {
  const active = await invoke<boolean>('tether_tunnel_toggle', {
    peerId,
    serviceId,
    remotePort,
    localPort,
  });
  return { ok: true, active };
}

export async function connectLiveAssist(code: string, pin: string): Promise<DeviceNode> {
  const dto = await invoke<LivePeerDto>('tether_assist_connect', { code, pin });
  return mapPeerDto(dto);
}

export async function updateLiveCoordServer(coordUrl: string): Promise<void> {
  try {
    window.localStorage?.setItem(COORD_STORAGE_KEY, coordUrl.trim());
  } catch {
    // ignore storage errors
  }
  if (!isTauriRuntime()) return;
  await invoke('tether_set_coord_url', { coordUrl: coordUrl.trim() }).catch(() => {});
}

export function subscribeLiveEvents(onEvent: (ev: LiveWsEvent) => void): () => void {
  if (!isTauriRuntime()) return () => {};
  let unlistenFn: (() => void) | null = null;
  let disposed = false;

  void listen<LiveWsEvent>('tether-event', (event) => {
    if (!disposed && event.payload) {
      onEvent(event.payload);
    }
  }).then((fn) => {
    if (disposed) {
      fn();
    } else {
      unlistenFn = fn;
    }
  });

  return () => {
    disposed = true;
    unlistenFn?.();
  };
}
