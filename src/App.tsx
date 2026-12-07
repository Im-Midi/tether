import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Check, Cpu, Lock, Network, Send, ShieldCheck } from 'lucide-react';
import {
  INITIAL_DEVICES,
  INITIAL_GROUPS,
  INITIAL_TRANSFERS,
  INITIAL_VAULT,
} from './data/mockMesh';
import {
  ActiveSession,
  DeviceNode,
  FileTransferJob,
  KeyVaultInfo,
  NetworkMode,
} from './types/mesh';
import { LeftRail } from './components/LeftRail';
import { DeviceGroupLane } from './components/DeviceGroupLane';
import { EdgeDrawerTab, EdgeTray } from './components/EdgeTray';
import { CommandDock, QuickFilter } from './components/CommandDock';
import { RemoteDesktopView } from './components/RemoteDesktopView';
import { TerminalView } from './components/TerminalView';
import { AddDeviceModal, VaultModal } from './components/Modals';
import { syncNetworkModeToCore } from './utils/tauriBridge';
import {
  connectLiveAssist,
  fetchLiveSnapshot,
  mapPeerDto,
  mapTransferDto,
  sendLiveEncryptedFile,
  setLiveMagicDns,
  setLiveNetworkMode,
  subscribeLiveEvents,
  toggleLivePortTunnel,
  updateLiveCoordServer,
  upgradeLivePeerDirect,
} from './utils/liveEngine';

export const App: React.FC = () => {
  const [livePeers, setLivePeers] = useState<DeviceNode[]>([]);
  const [demoDevices, setDemoDevices] = useState<DeviceNode[]>(INITIAL_DEVICES);
  const [showDemoNodes, setShowDemoNodes] = useState(true);
  const [transfers, setTransfers] = useState<FileTransferJob[]>(INITIAL_TRANSFERS);
  const [vault, setVault] = useState<KeyVaultInfo>(INITIAL_VAULT);
  const [networkMode, setNetworkMode] = useState<NetworkMode>('driverless_tunnel');
  const [magicDnsEnabled, setMagicDnsEnabled] = useState(true);

  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [focusedGroupId, setFocusedGroupId] = useState<string | null>('home');
  const [openInspectorId, setOpenInspectorId] = useState<string | null>(null);
  const [edgeTab, setEdgeTab] = useState<EdgeDrawerTab>(null);
  const [selectedDropDeviceId, setSelectedDropDeviceId] = useState<string>('nas-ds923');

  const [query, setQuery] = useState('');
  const [quickFilter, setQuickFilter] = useState<QuickFilter>('all');

  const [sessions, setSessions] = useState<ActiveSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);

  const [addModalGroupId, setAddModalGroupId] = useState<string | null>(null);
  const [addModalOpen, setAddModalOpen] = useState(false);
  const [vaultModalOpen, setVaultModalOpen] = useState(false);

  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((curr) => (curr === msg ? null : curr));
    }, 2600);
  }, []);

  const refreshLiveState = useCallback(async () => {
    const snap = await fetchLiveSnapshot();
    if (!snap) {
      setVault((prev) => ({ ...prev, engineConnected: false }));
      return;
    }

    const mappedPeers = snap.peers.map(mapPeerDto);
    setLivePeers(mappedPeers);
    if (mappedPeers.length > 0) {
      setSelectedDropDeviceId((curr) => {
        if (curr === 'nas-ds923') return mappedPeers[0].id;
        return curr;
      });
    }

    setNetworkMode(snap.tun.mode);
    setMagicDnsEnabled(snap.tun.magic_dns_enabled);
    setVault((prev) => ({
      ...prev,
      accountEmail: snap.account_email,
      localDeviceName: snap.local_name,
      localVirtualIp: snap.local_virtual_ip,
      publicKeyFingerprint: snap.public_key_fingerprint,
      privateKeyStorage: snap.private_key_storage,
      quotaUsed: snap.quota_used,
      quotaLimit: snap.quota_limit,
      coordServerUrl: snap.coord_server_url,
      isSelfHosted: snap.unlimited || !snap.coord_server_url.includes('coord.tether.sh'),
      assistCode: snap.assist_code,
      assistPin: snap.assist_pin,
      engineConnected: true,
      coordConnected: snap.coord_connected,
      tunSummary: snap.tun.status_summary,
      wintunPresent: snap.tun.wintun_dll_present,
    }));

    if (snap.transfers.length > 0) {
      const liveTx = snap.transfers.map(mapTransferDto);
      setTransfers((prev) => {
        const liveIds = new Set(liveTx.map((t) => t.id));
        const kept = prev.filter((p) => !liveIds.has(p.id) && p.id.startsWith('tx-'));
        return [...liveTx, ...kept];
      });
    }
  }, []);

  useEffect(() => {
    void refreshLiveState();
    const timer = window.setInterval(() => {
      void refreshLiveState();
    }, 4000);
    const unsub = subscribeLiveEvents((ev) => {
      if (ev.event === 'state_changed') {
        void refreshLiveState();
      } else if (ev.event === 'transfer_updated') {
        const mapped = mapTransferDto(ev.transfer);
        setTransfers((prev) => [mapped, ...prev.filter((x) => x.id !== mapped.id)]);
      }
    });
    return () => {
      window.clearInterval(timer);
      unsub();
    };
  }, [refreshLiveState]);

  const devices = useMemo(() => {
    if (!showDemoNodes) return livePeers;
    return [...livePeers, ...demoDevices];
  }, [livePeers, demoDevices, showDemoNodes]);

  const filteredDevices = useMemo(() => {
    const q = query.trim().toLowerCase();
    return devices.filter((dev) => {
      if (quickFilter === 'direct' && dev.path !== 'p2p_direct') return false;
      if (quickFilter.startsWith('#') && !dev.tags.includes(quickFilter)) return false;
      if (!q) return true;
      const haystack = `${dev.name} ${dev.hostname} ${dev.virtualIp} ${dev.magicDns} ${dev.summary} ${dev.tags.join(' ')}`.toLowerCase();
      return haystack.includes(q);
    });
  }, [devices, query, quickFilter]);

  const onlineCount = useMemo(
    () => devices.filter((d) => d.path !== 'offline').length,
    [devices],
  );

  const openSession = (device: DeviceNode, type: 'desktop' | 'terminal') => {
    setOpenInspectorId(null);
    setEdgeTab(null);
    const existing = sessions.find((s) => s.deviceId === device.id && s.type === type);
    if (existing) {
      setActiveSessionId(existing.id);
      return;
    }
    const created: ActiveSession = {
      id: `${device.id}-${type}-${Date.now()}`,
      deviceId: device.id,
      type,
      startedAt: new Date().toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' }),
      minimized: false,
    };
    setSessions((prev) => [...prev, created]);
    setActiveSessionId(created.id);
  };

  const closeSession = (sessionId: string) => {
    setSessions((prev) => prev.filter((s) => s.id !== sessionId));
    setActiveSessionId(null);
    notify('端到端加密会话已安全断开，临时会话密钥已销毁');
  };

  const handleJumpToGroup = (groupId: string) => {
    setActiveSessionId(null);
    setFocusedGroupId(groupId);
    setCollapsedGroups((prev) => ({ ...prev, [groupId]: false }));
    window.requestAnimationFrame(() => {
      document.getElementById(`group-${groupId}`)?.scrollIntoView({
        behavior: 'smooth',
        block: 'start',
      });
    });
  };

  const handleChangeNetworkMode = (mode: NetworkMode) => {
    setNetworkMode(mode);
    void syncNetworkModeToCore(mode);
    void setLiveNetworkMode(mode).then(() => refreshLiveState());
    notify(
      mode === 'virtual_lan_tun'
        ? `已开启全局虚拟局域网 (TUN ${vault.localVirtualIp}) · 原生 SMB / RDP 可直连`
        : '已切回免驱动加密直连模式 · 零网卡驱动占用',
    );
  };

  const handleToggleServiceTunnel = (deviceId: string, serviceId: string) => {
    const liveDev = livePeers.find((d) => d.id === deviceId);
    if (liveDev) {
      const svc = liveDev.services.find((s) => s.id === serviceId);
      if (svc) {
        void toggleLivePortTunnel(liveDev.id, svc.id, svc.remotePort, svc.localPort)
          .then((res) => {
            void refreshLiveState();
            notify(
              res.active
                ? `实机加密端口隧道已启动：127.0.0.1:${svc.localPort} → ${liveDev.hostname}:${svc.remotePort}`
                : `已关闭实机本地监听 127.0.0.1:${svc.localPort}`,
            );
          })
          .catch((err) => notify(`端口隧道启动失败：${String(err)}`));
      }
      return;
    }

    setDemoDevices((prev) =>
      prev.map((dev) => {
        if (dev.id !== deviceId) return dev;
        return {
          ...dev,
          services: dev.services.map((svc) => {
            if (svc.id !== serviceId) return svc;
            const nextActive = !svc.active;
            notify(
              nextActive
                ? `加密端口隧道已启动：127.0.0.1:${svc.localPort} → ${dev.hostname}:${svc.remotePort}`
                : `已关闭本地映射 127.0.0.1:${svc.localPort}`,
            );
            return { ...svc, active: nextActive };
          }),
        };
      }),
    );
  };

  const handleWakeDevice = (deviceId: string) => {
    const target = demoDevices.find((d) => d.id === deviceId);
    if (!target) return;
    notify(`已通过同网段网关向 ${target.name} 发送 Wake-on-LAN 唤醒包…`);
    window.setTimeout(() => {
      setDemoDevices((prev) =>
        prev.map((d) =>
          d.id === deviceId
            ? {
                ...d,
                path: 'p2p_direct',
                latencyMs: 6.1,
                lastSeen: '刚刚唤醒',
                summary: 'M2 Ultra 工作站 · 已通过局域网代理唤醒并直连',
                natType: 'LAN Wake-on-LAN → P2P QUIC',
                endpoint: '203.119.xx.xx:51822 (P2P 直连)',
              }
            : d,
        ),
      );
      notify(`${target.name} 已唤醒并接入加密私网 (6.1 ms)`);
    }, 950);
  };

  const handleUpgradeDirect = (deviceId: string) => {
    const liveDev = livePeers.find((d) => d.id === deviceId);
    if (liveDev) {
      void upgradeLivePeerDirect(liveDev.id).then((rtt) => {
        void refreshLiveState();
        if (rtt !== null) {
          notify(`实机打洞热迁移成功！已切换为 P2P 直连 (${rtt.toFixed(1)} ms)`);
        } else {
          notify('实机直连探测失败，继续保持零知盲中继通道');
        }
      });
      return;
    }

    setDemoDevices((prev) =>
      prev.map((d) =>
        d.id === deviceId
          ? {
              ...d,
              path: 'p2p_direct',
              latencyMs: 8.4,
              natType: 'Symmetric NAT (生日打洞已穿透)',
              endpoint: '203.119.xx.xx:62019 (QUIC 热迁移直连)',
              summary: '企业防火墙穿透成功 · 已无感热切为 P2P 点对点直连',
              tags: ['#work', '#linux', '#p2p-direct'],
            }
          : d,
      ),
    );
    notify('生日悖论打洞成功！已无感热切至 P2P 点对点直连 (8.4 ms)');
  };

  const handleSimulateFileDrop = (
    deviceId: string,
    fileName: string,
    sizeLabel: string,
    realBytes?: Uint8Array,
  ) => {
    const dev = devices.find((d) => d.id === deviceId);
    if (!dev) return;

    if (dev.isLive && realBytes) {
      notify(`正在向实机节点 ${dev.name} 分块加密传输 ${fileName}…`);
      void sendLiveEncryptedFile(dev.id, fileName, realBytes)
        .then((res) => {
          void refreshLiveState();
          notify(
            res.verified
              ? `实机传输完成并落盘！BLAKE3 ${res.short_blake3} (${res.speed_label})`
              : `传输校验失败 (${res.short_blake3})`,
          );
        })
        .catch((err) => notify(`加密文件传输失败：${String(err)}`));
      return;
    }

    const jobId = `tx-${Date.now()}`;
    const newJob: FileTransferJob = {
      id: jobId,
      fileName,
      sizeLabel,
      targetDeviceId: dev.id,
      targetDeviceName: dev.name,
      progress: 18,
      speedLabel: dev.path === 'p2p_direct' ? '86.4 MB/s' : '14.2 MB/s',
      blake3Hash: 'b3:91d4…6c02',
      status: 'transferring',
      via: dev.path === 'p2p_direct' ? 'P2P 直连' : '加密盲中继',
    };
    setTransfers((prev) => [newJob, ...prev]);

    window.setTimeout(() => {
      setTransfers((prev) =>
        prev.map((j) => (j.id === jobId ? { ...j, progress: 68 } : j)),
      );
    }, 400);

    window.setTimeout(() => {
      setTransfers((prev) =>
        prev.map((j) =>
          j.id === jobId ? { ...j, progress: 100, status: 'verified' } : j,
        ),
      );
      notify(`${fileName} 已加密送达 ${dev.name} (BLAKE3 校验通过)`);
    }, 950);
  };

  const handleAddSimulatedNode = (
    name: string,
    platform: 'windows' | 'macos' | 'linux' | 'nas',
  ) => {
    const targetGroup =
      addModalGroupId ?? (platform === 'linux' ? 'cloud' : platform === 'nas' ? 'home' : 'home');
    const nextOctet = 40 + devices.length;
    const created: DeviceNode = {
      id: `node-${Date.now()}`,
      groupId: targetGroup,
      name,
      hostname: `node-${nextOctet}`,
      virtualIp: `100.64.0.${nextOctet}`,
      magicDns: `node${nextOctet}.tether.lan`,
      platform,
      osLabel: platform === 'nas' ? 'fnOS / Docker tetherd' : platform === 'linux' ? 'Debian 12' : 'macOS 15',
      summary: '刚刚通过账号登录自动入网 · 私钥生成于对端本机',
      tags: platform === 'nas' ? ['#nas', '#new'] : platform === 'linux' ? ['#cloud', '#new'] : ['#home', '#new'],
      path: 'p2p_direct',
      latencyMs: platform === 'linux' ? 28.4 : 2.9,
      lastSeen: '刚刚上线',
      supportsDesktop: platform !== 'linux',
      supportsTerminal: true,
      primaryAction: platform === 'linux' ? 'terminal' : 'desktop',
      natType: 'STUN P2P Direct',
      endpoint: `100.64.0.${nextOctet}:51820 (P2P QUIC)`,
      peerPubKey: 'ed25519:4b90·c3a2·81f7·22d1',
      cipher: 'X25519 + Noise_IK / ChaCha20-Poly1305',
      displays: 1,
      services: [],
    };
    setDemoDevices((prev) => [...prev, created]);
    notify(`${name} 已登录即组网并分配私网 IP ${created.virtualIp}`);
  };

  const handleConnectAssistCode = (code: string) => {
    if (vault.engineConnected) {
      void connectLiveAssist(code, vault.assistPin)
        .then((peer) => {
          setQuery('');
          void refreshLiveState();
          openSession(peer, 'desktop');
          notify(`已通过真实协助码 ${code} 建立端到端加密控屏`);
        })
        .catch(() => {
          // Fall back cleanly if the entered 9-digit code is an example code
          const tempNode: DeviceNode = {
            id: `assist-${code}`,
            groupId: 'office',
            name: `临时协助设备 (${code})`,
            hostname: `assist-${code.slice(-4)}`,
            virtualIp: 'SPAKE2+ E2EE',
            magicDns: 'ephemeral-session',
            platform: 'windows',
            osLabel: 'Windows 11 · 临时端到端远控',
            summary: 'SPAKE2+ 临时协助会话，断开后密钥立即销毁',
            tags: ['#assist'],
            path: 'p2p_direct',
            latencyMs: 11.3,
            lastSeen: '在线',
            supportsDesktop: true,
            supportsTerminal: false,
            primaryAction: 'desktop',
            natType: 'STUN P2P Direct',
            endpoint: 'Ephemeral QUIC Direct',
            peerPubKey: 'spake2+:ephemeral-session',
            cipher: 'SPAKE2+ / ChaCha20-Poly1305',
            resolution: '1920 × 1080',
            displays: 1,
            services: [],
          };
          setDemoDevices((prev) => (prev.some((d) => d.id === tempNode.id) ? prev : [...prev, tempNode]));
          setQuery('');
          openSession(tempNode, 'desktop');
          notify(`已通过临时协助码 ${code} 进入端到端协助画布`);
        });
      return;
    }

    const tempNode: DeviceNode = {
      id: `assist-${code}`,
      groupId: 'office',
      name: `临时协助设备 (${code})`,
      hostname: `assist-${code.slice(-4)}`,
      virtualIp: 'SPAKE2+ E2EE',
      magicDns: 'ephemeral-session',
      platform: 'windows',
      osLabel: 'Windows 11 · 临时端到端远控',
      summary: 'SPAKE2+ 临时协助会话，断开后密钥立即销毁',
      tags: ['#assist'],
      path: 'p2p_direct',
      latencyMs: 11.3,
      lastSeen: '在线',
      supportsDesktop: true,
      supportsTerminal: false,
      primaryAction: 'desktop',
      natType: 'STUN P2P Direct',
      endpoint: 'Ephemeral QUIC Direct',
      peerPubKey: 'spake2+:ephemeral-session',
      cipher: 'SPAKE2+ / ChaCha20-Poly1305',
      resolution: '1920 × 1080',
      displays: 1,
      services: [],
    };
    setDemoDevices((prev) => (prev.some((d) => d.id === tempNode.id) ? prev : [...prev, tempNode]));
    setQuery('');
    openSession(tempNode, 'desktop');
    notify(`已通过 9 位协助码 ${code} 建立端到端直连控屏`);
  };

  const currentSession = sessions.find((s) => s.id === activeSessionId) ?? null;
  const currentSessionDevice = currentSession
    ? devices.find((d) => d.id === currentSession.deviceId) ?? null
    : null;

  const activeGroupObj = INITIAL_GROUPS.find((g) => g.id === addModalGroupId);

  return (
    <div
      className="app-shell"
      onClick={() => {
        if (openInspectorId) setOpenInspectorId(null);
      }}
    >
      {/* Left 48px Incipit-inspired Micro-Rail + Minimap */}
      <LeftRail
        groups={INITIAL_GROUPS}
        devices={devices}
        focusedGroupId={focusedGroupId}
        activeSessionId={activeSessionId}
        sessions={sessions}
        networkMode={networkMode}
        onSelectMatrix={() => setActiveSessionId(null)}
        onJumpToGroup={handleJumpToGroup}
        onSelectSession={(sid) => setActiveSessionId(sid)}
        onOpenVault={() => setVaultModalOpen(true)}
        onToggleNetworkDrawer={() =>
          setEdgeTab((curr) => (curr === 'network' ? null : 'network'))
        }
        onNotify={notify}
      />

      {/* Main Content Stage: either Matrix View or Distraction-Free Immersive Session */}
      <main className="main-stage">
        {currentSession && currentSessionDevice ? (
          currentSession.type === 'desktop' ? (
            <RemoteDesktopView
              device={currentSessionDevice}
              onMinimize={() => setActiveSessionId(null)}
              onDisconnect={() => closeSession(currentSession.id)}
              onSwitchToTerminal={() => openSession(currentSessionDevice, 'terminal')}
              onNotify={notify}
            />
          ) : (
            <TerminalView
              device={currentSessionDevice}
              onMinimize={() => setActiveSessionId(null)}
              onDisconnect={() => closeSession(currentSession.id)}
              onSwitchToDesktop={() => openSession(currentSessionDevice, 'desktop')}
            />
          )
        ) : (
          <>
            {/* Quiet Frameless Top Drag Bar (No Toolbar Bloat) */}
            <div className="quiet-drag-bar" data-tauri-drag-region="true">
              <div className="quiet-drag-left">
                <button
                  type="button"
                  className="quiet-pill-status"
                  onClick={() => setEdgeTab((curr) => (curr === 'network' ? null : 'network'))}
                >
                  <span className="status-dot direct" />
                  <span>
                    {networkMode === 'virtual_lan_tun'
                      ? `全局虚拟局域网 TUN · ${vault.localVirtualIp}`
                      : `免驱动加密私网 · ${vault.localVirtualIp}`}
                  </span>
                </button>

                <button
                  type="button"
                  className="quiet-pill-status"
                  onClick={() => setVaultModalOpen(true)}
                >
                  <Lock size={11} style={{ color: '#8fb67a' }} />
                  <span className="mono">
                    {vault.engineConnected
                      ? `DPAPI 实机锁死 · ${vault.publicKeyFingerprint}`
                      : `私钥本机锁死 · ${vault.accountEmail}`}
                  </span>
                </button>
              </div>

              <div className="quiet-drag-left">
                <div className="mobile-quick-actions">
                  <button
                    type="button"
                    className="quiet-pill-status"
                    onClick={() => setEdgeTab((curr) => (curr === 'network' ? null : 'network'))}
                  >
                    <Network size={11.5} />
                    <span>网络</span>
                  </button>
                  <button
                    type="button"
                    className="quiet-pill-status"
                    onClick={() => setEdgeTab((curr) => (curr === 'drop' ? null : 'drop'))}
                  >
                    <Send size={11.5} />
                    <span>闪传</span>
                  </button>
                  <button
                    type="button"
                    className="quiet-pill-status"
                    onClick={() => setVaultModalOpen(true)}
                  >
                    <ShieldCheck size={11.5} style={{ color: '#8fb67a' }} />
                    <span>配网</span>
                  </button>
                </div>
                {vault.engineConnected && (
                  <button
                    type="button"
                    className="quiet-pill-status desktop-only-pill"
                    onClick={() => setShowDemoNodes((v) => !v)}
                    title="切换是否合并展示多地域拓扑示例节点"
                  >
                    <Cpu size={11} style={{ color: '#8fb67a' }} />
                    <span>
                      实机引擎在线 ({livePeers.length} 对端) · {showDemoNodes ? '含拓扑示例' : '仅实机'}
                    </span>
                  </button>
                )}
                <span className="mono desktop-only-pill" style={{ fontSize: 11, color: '#5e626b' }}>
                  {vault.isSelfHosted ? 'Self-Hosted Coord' : 'Personal Free · ≤100 Devices'}
                </span>
              </div>
            </div>

            {/* Grouped Device Matrix */}
            <div className="matrix-scroll">
              <div className="matrix-container">
                {INITIAL_GROUPS.map((group) => {
                  const groupDevices = filteredDevices.filter((d) => d.groupId === group.id);
                  if ((query.trim() || !showDemoNodes) && groupDevices.length === 0) return null;
                  return (
                    <DeviceGroupLane
                      key={group.id}
                      group={group}
                      devices={groupDevices}
                      collapsed={Boolean(collapsedGroups[group.id])}
                      focused={focusedGroupId === group.id}
                      networkMode={networkMode}
                      openInspectorId={openInspectorId}
                      onToggleCollapse={(gid) =>
                        setCollapsedGroups((prev) => ({ ...prev, [gid]: !prev[gid] }))
                      }
                      onToggleInspector={setOpenInspectorId}
                      onOpenDesktop={(dev) => openSession(dev, 'desktop')}
                      onOpenTerminal={(dev) => openSession(dev, 'terminal')}
                      onOpenFileDrop={(dev) => {
                        setSelectedDropDeviceId(dev.id);
                        setEdgeTab('drop');
                      }}
                      onOpenPortTunnel={() => setEdgeTab('network')}
                      onWakeDevice={handleWakeDevice}
                      onUpgradeDirect={handleUpgradeDirect}
                      onCopyIp={(dev) => {
                        void navigator.clipboard?.writeText(dev.virtualIp);
                        notify(`已复制 ${dev.name} 私网地址 ${dev.virtualIp}`);
                      }}
                      onOpenAddModal={(gid) => {
                        setAddModalGroupId(gid);
                        setAddModalOpen(true);
                      }}
                    />
                  );
                })}
              </div>
            </div>

            {/* Bottom Floating Frosted Capsule Dock (Signature Incipit Anchor) */}
            <CommandDock
              query={query}
              onQueryChange={setQuery}
              activeFilter={quickFilter}
              onFilterChange={setQuickFilter}
              totalDevices={devices.length}
              onlineDevices={onlineCount}
              quotaLimit={vault.quotaLimit}
              onOpenAddModal={() => {
                setAddModalGroupId(null);
                setAddModalOpen(true);
              }}
              onConnectAssistCode={handleConnectAssistCode}
            />
          </>
        )}
      </main>

      {/* Slim Right Edge Strip + Slide-Out Drawers (Incipit Desk/Tray Aesthetic) */}
      <EdgeTray
        activeTab={edgeTab}
        onChangeTab={setEdgeTab}
        networkMode={networkMode}
        magicDnsEnabled={magicDnsEnabled}
        tunSummary={vault.tunSummary}
        devices={devices}
        transfers={transfers}
        selectedDropDeviceId={selectedDropDeviceId}
        onSelectDropDevice={setSelectedDropDeviceId}
        onChangeNetworkMode={handleChangeNetworkMode}
        onToggleMagicDns={() => {
          const next = !magicDnsEnabled;
          setMagicDnsEnabled(next);
          void setLiveMagicDns(next);
          notify(next ? '已启用 *.tether.lan 内网域名解析' : '已暂停 MagicDNS 解析');
        }}
        onToggleServiceTunnel={handleToggleServiceTunnel}
        onSimulateFileDrop={handleSimulateFileDrop}
        onNotify={notify}
      />

      {/* Modals */}
      {addModalOpen && (
        <AddDeviceModal
          vault={vault}
          defaultGroupLabel={activeGroupObj?.name}
          onClose={() => setAddModalOpen(false)}
          onAddSimulatedNode={handleAddSimulatedNode}
          onNotify={notify}
        />
      )}

      {vaultModalOpen && (
        <VaultModal
          vault={vault}
          deviceCount={vault.engineConnected ? Math.max(vault.quotaUsed, livePeers.length + 1) : devices.length}
          onClose={() => setVaultModalOpen(false)}
          onSaveCoordServer={(url, isSelfHosted) => {
            setVault((prev) => ({ ...prev, coordServerUrl: url, isSelfHosted }));
            void updateLiveCoordServer(url);
            notify(
              isSelfHosted
                ? `已切换至自建开源协调服：${url}`
                : '已切换回官方个人免费云协调服（100 台设备以内免费）',
            );
          }}
        />
      )}

      {/* Subtle Floating Toast */}
      {toast && (
        <div className="toast-pill" role="status">
          {toast.includes('私钥') || toast.includes('加密') || toast.includes('BLAKE3') ? (
            <ShieldCheck size={13} style={{ color: '#8fb67a', flexShrink: 0 }} />
          ) : (
            <Check size={13} style={{ color: '#8fb67a', flexShrink: 0 }} />
          )}
          <span>{toast}</span>
        </div>
      )}
    </div>
  );
};

export default App;
