export type ConnectionPath = 'p2p_direct' | 'derp_relay' | 'offline';

export type NetworkMode = 'driverless_tunnel' | 'virtual_lan_tun';

export type DevicePlatform = 'windows' | 'macos' | 'linux' | 'nas';

export type PrimaryAction = 'desktop' | 'terminal' | 'web';

export interface DevicePortService {
  id: string;
  name: string;
  protocol: 'http' | 'https' | 'smb' | 'tcp';
  remotePort: number;
  localPort: number;
  active: boolean;
}

export interface DeviceNode {
  id: string;
  groupId: string;
  name: string;
  hostname: string;
  virtualIp: string;
  magicDns: string;
  platform: DevicePlatform;
  osLabel: string;
  summary: string;
  tags: string[];
  path: ConnectionPath;
  latencyMs: number | null;
  lastSeen: string;
  supportsDesktop: boolean;
  supportsTerminal: boolean;
  supportsWol?: boolean;
  primaryAction: PrimaryAction;
  natType: string;
  endpoint: string;
  peerPubKey: string;
  cipher: string;
  relayRegion?: string;
  resolution?: string;
  displays?: number;
  cpuUsage?: number;
  memSummary?: string;
  isLive?: boolean;
  services: DevicePortService[];
}

export interface DeviceGroup {
  id: string;
  name: string;
  subtitle: string;
  icon: 'home' | 'work' | 'cloud';
}

export interface FileTransferJob {
  id: string;
  fileName: string;
  sizeLabel: string;
  targetDeviceId: string;
  targetDeviceName: string;
  progress: number;
  speedLabel: string;
  blake3Hash: string;
  savedPath?: string;
  status: 'transferring' | 'verified';
  via: 'P2P 直连' | '加密盲中继';
}

export interface ActiveSession {
  id: string;
  deviceId: string;
  type: 'desktop' | 'terminal';
  startedAt: string;
  minimized: boolean;
}

export interface KeyVaultInfo {
  accountEmail: string;
  localDeviceName: string;
  localVirtualIp: string;
  identityAlgo: string;
  transportAlgo: string;
  publicKeyFingerprint: string;
  privateKeyStorage: string;
  quotaUsed: number;
  quotaLimit: number;
  coordServerUrl: string;
  isSelfHosted: boolean;
  assistCode: string;
  assistPin: string;
  engineConnected?: boolean;
  coordConnected?: boolean;
  tunSummary?: string;
  wintunPresent?: boolean;
}
