import React, { useState } from 'react';
import {
  ChevronRight,
  Cpu,
  Globe,
  HardDrive,
  Laptop,
  Lock,
  Monitor,
  Power,
  RefreshCw,
  Send,
  Server,
  Terminal,
  X,
} from 'lucide-react';
import { DeviceNode, NetworkMode } from '../types/mesh';

interface DeviceCardProps {
  device: DeviceNode;
  networkMode: NetworkMode;
  inspectorOpen: boolean;
  onToggleInspector: (deviceId: string | null) => void;
  onOpenDesktop: (device: DeviceNode) => void;
  onOpenTerminal: (device: DeviceNode) => void;
  onOpenFileDrop: (device: DeviceNode) => void;
  onOpenPortTunnel: (device: DeviceNode) => void;
  onWakeDevice: (deviceId: string) => void;
  onUpgradeDirect: (deviceId: string) => void;
  onCopyIp: (device: DeviceNode) => void;
}

function PlatformIcon({ platform }: { platform: DeviceNode['platform'] }) {
  switch (platform) {
    case 'nas':
      return <HardDrive size={13} strokeWidth={1.6} />;
    case 'windows':
      return <Monitor size={13} strokeWidth={1.6} />;
    case 'macos':
      return <Laptop size={13} strokeWidth={1.6} />;
    case 'linux':
      return <Server size={13} strokeWidth={1.6} />;
    default:
      return <Cpu size={13} strokeWidth={1.6} />;
  }
}

export const DeviceCard: React.FC<DeviceCardProps> = ({
  device,
  networkMode,
  inspectorOpen,
  onToggleInspector,
  onOpenDesktop,
  onOpenTerminal,
  onOpenFileDrop,
  onOpenPortTunnel,
  onWakeDevice,
  onUpgradeDirect,
  onCopyIp,
}) => {
  const [copied, setCopied] = useState(false);
  const [upgrading, setUpgrading] = useState(false);

  const isOffline = device.path === 'offline';
  const isDirect = device.path === 'p2p_direct';

  const handleIpClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    onCopyIp(device);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1200);
  };

  const handlePrimaryConnect = () => {
    if (isOffline) {
      onWakeDevice(device.id);
      return;
    }
    if (device.primaryAction === 'desktop' && device.supportsDesktop) {
      onOpenDesktop(device);
    } else {
      onOpenTerminal(device);
    }
  };

  const handleTriggerUpgrade = () => {
    setUpgrading(true);
    window.setTimeout(() => {
      setUpgrading(false);
      onUpgradeDirect(device.id);
    }, 650);
  };

  return (
    <article className={`device-card ${isOffline ? 'offline' : ''}`}>
      {/* Header Row: Name + Tabular Virtual IP */}
      <div>
        <div className="card-top">
          <div className="card-title-group">
            <span className="card-platform-icon">
              <PlatformIcon platform={device.platform} />
            </span>
            <h3 className="card-title" title={device.name}>
              {device.name}
            </h3>
            {device.isLive && (
              <span
                className="mono"
                style={{
                  fontSize: 9.5,
                  padding: '1px 5px',
                  borderRadius: 4,
                  color: '#8fb67a',
                  background: 'rgba(143, 182, 122, 0.1)',
                  border: '1px solid rgba(143, 182, 122, 0.25)',
                  flexShrink: 0,
                }}
              >
                LIVE
              </span>
            )}
          </div>
          <button
            type="button"
            className={`ip-copy-btn mono ${networkMode === 'virtual_lan_tun' && !isOffline ? 'tun-active' : ''}`}
            onClick={handleIpClick}
            title={
              networkMode === 'virtual_lan_tun'
                ? `点击复制虚拟局域网 IP (${device.magicDns})`
                : '点击复制私网地址'
            }
          >
            {copied ? '已复制' : device.virtualIp}
          </button>
        </div>

        {/* 1-line calm subtitle */}
        <p className="card-summary" title={`${device.osLabel} · ${device.summary}`}>
          {device.summary}
        </p>

        {/* Micro tag pills (Incipit style) */}
        <div className="card-tags">
          {device.tags.map((tag) => (
            <span key={tag} className="tag-pill">
              {tag}
            </span>
          ))}
          {device.services.length > 0 && !isOffline && (
            <span className="tag-pill mono">:{device.services[0].remotePort}</span>
          )}
        </div>
      </div>

      {/* Footer Row: E2EE Link Telemetry + Quiet Actions */}
      <div className="card-footer">
        <button
          type="button"
          className={`link-badge-btn ${isDirect ? 'direct' : device.path === 'derp_relay' ? 'relay' : ''}`}
          onClick={(e) => {
            e.stopPropagation();
            onToggleInspector(inspectorOpen ? null : device.id);
          }}
          title="查看端到端加密与链路透视详情"
        >
          <span
            className={`status-dot ${isDirect ? 'direct' : device.path === 'derp_relay' ? 'relay' : 'offline'}`}
          />
          {isDirect && (
            <span className="mono">P2P 直连 · {device.latencyMs?.toFixed(1)} ms</span>
          )}
          {device.path === 'derp_relay' && (
            <span className="mono">加密中继 · {device.latencyMs?.toFixed(1)} ms</span>
          )}
          {isOffline && <span>休眠 · {device.lastSeen}</span>}
        </button>

        <div className="card-actions">
          {isOffline ? (
            <button
              type="button"
              className="card-action-btn"
              onClick={() => onWakeDevice(device.id)}
              title="通过家庭/公司在线网关发送 Wake-on-LAN 魔术包"
            >
              <Power size={12} strokeWidth={1.6} />
              <span>远程唤醒</span>
            </button>
          ) : (
            <>
              {device.supportsDesktop && (
                <button
                  type="button"
                  className="card-action-btn"
                  onClick={() => onOpenDesktop(device)}
                  title="打开沉浸式端到端加密远程桌面"
                >
                  <Monitor size={12} strokeWidth={1.6} />
                  <span>控屏</span>
                </button>
              )}
              {device.supportsTerminal && (
                <button
                  type="button"
                  className="card-action-btn"
                  onClick={() => onOpenTerminal(device)}
                  title="免 22 端口直连加密 SSH 终端"
                >
                  <Terminal size={12} strokeWidth={1.6} />
                  {!device.supportsDesktop && <span>终端</span>}
                </button>
              )}
              <button
                type="button"
                className="card-action-btn"
                onClick={() => onOpenFileDrop(device)}
                title="P2P 加密文件闪传"
              >
                <Send size={11.5} strokeWidth={1.6} />
              </button>
              {device.services.length > 0 && (
                <button
                  type="button"
                  className="card-action-btn"
                  onClick={() => onOpenPortTunnel(device)}
                  title={`一键映射 ${device.services[0].name}`}
                >
                  <Globe size={11.5} strokeWidth={1.6} />
                </button>
              )}
              <button
                type="button"
                className="card-action-btn primary-go"
                onClick={handlePrimaryConnect}
                aria-label={`进入 ${device.name}`}
              >
                <ChevronRight size={13} strokeWidth={1.7} />
              </button>
            </>
          )}
        </div>
      </div>

      {/* Inline Frosted E2EE Path Inspector Popover */}
      {inspectorOpen && (
        <div
          className="e2ee-popover"
          onClick={(e) => e.stopPropagation()}
          role="dialog"
          aria-label="端到端加密链路透视"
        >
          <div className="e2ee-pop-header">
            <span className="e2ee-pop-title">
              <Lock size={12} strokeWidth={1.8} style={{ color: '#8fb67a' }} />
              <span>零知识加密链路透视</span>
            </span>
            <button
              type="button"
              className="group-toggle"
              onClick={() => onToggleInspector(null)}
              aria-label="关闭透视浮层"
            >
              <X size={13} />
            </button>
          </div>

          <div className="e2ee-kv-list">
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">加密协议</span>
              <span className="e2ee-kv-val mono">{device.cipher}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">对端公钥</span>
              <span className="e2ee-kv-val mono">{device.peerPubKey}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">NAT 路径</span>
              <span className="e2ee-kv-val">{device.natType}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">传输端点</span>
              <span className="e2ee-kv-val mono">{device.endpoint}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">中继可见明文</span>
              <span className="e2ee-kv-val safe mono">0 Bytes (私钥锁定本机)</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">MagicDNS</span>
              <span className="e2ee-kv-val mono">{device.magicDns}</span>
            </div>
          </div>

          {device.path === 'derp_relay' && (
            <button
              type="button"
              className="e2ee-upgrade-btn"
              onClick={handleTriggerUpgrade}
              disabled={upgrading}
            >
              <RefreshCw size={12} className={upgrading ? 'spin' : ''} />
              <span>{upgrading ? '正在并发探测 UDP 端口打洞…' : '尝试生日打洞升级为 P2P 直连'}</span>
            </button>
          )}
        </div>
      )}
    </article>
  );
};
