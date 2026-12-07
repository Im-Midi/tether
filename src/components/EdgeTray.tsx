import React, { useRef, useState } from 'react';
import {
  ArrowUpRight,
  CheckCircle2,
  ExternalLink,
  FolderUp,
  Layers,
  Network,
  Send,
  Upload,
  X,
} from 'lucide-react';
import { DeviceNode, FileTransferJob, NetworkMode } from '../types/mesh';

export type EdgeDrawerTab = 'network' | 'drop' | null;

interface EdgeTrayProps {
  activeTab: EdgeDrawerTab;
  onChangeTab: (tab: EdgeDrawerTab) => void;
  networkMode: NetworkMode;
  magicDnsEnabled: boolean;
  tunSummary?: string;
  devices: DeviceNode[];
  transfers: FileTransferJob[];
  selectedDropDeviceId: string;
  onSelectDropDevice: (deviceId: string) => void;
  onChangeNetworkMode: (mode: NetworkMode) => void;
  onToggleMagicDns: () => void;
  onToggleServiceTunnel: (deviceId: string, serviceId: string) => void;
  onSimulateFileDrop: (deviceId: string, fileName: string, sizeLabel: string, realBytes?: Uint8Array) => void;
  onNotify: (msg: string) => void;
}

const SAMPLE_FILES = [
  { name: 'tether-e2ee-verified-sample.txt', size: '64.0 KB' },
  { name: 'Synology-Backup-Manifest.json', size: '128.0 KB' },
  { name: 'docker-compose.prod.yml', size: '14.8 KB' },
];

function fmtBytes(n: number): string {
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${n} B`;
}

export const EdgeTray: React.FC<EdgeTrayProps> = ({
  activeTab,
  onChangeTab,
  networkMode,
  magicDnsEnabled,
  tunSummary,
  devices,
  transfers,
  selectedDropDeviceId,
  onSelectDropDevice,
  onChangeNetworkMode,
  onToggleMagicDns,
  onToggleServiceTunnel,
  onSimulateFileDrop,
  onNotify,
}) => {
  const [sampleIdx, setSampleIdx] = useState(0);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const onlineDevices = devices.filter((d) => d.path !== 'offline');
  const allServices = devices.flatMap((dev) =>
    dev.services.map((svc) => ({ device: dev, service: svc })),
  );

  const selectedDevice = devices.find((d) => d.id === selectedDropDeviceId);

  const handleQuickDrop = () => {
    const file = SAMPLE_FILES[sampleIdx % SAMPLE_FILES.length];
    setSampleIdx((n) => n + 1);
    const payload = new TextEncoder().encode(
      `Tether E2EE Verified File Transfer\nFile: ${file.name}\nTimestamp: ${new Date().toISOString()}\nZero-Knowledge Payload Verified via BLAKE3.\n`,
    );
    onSimulateFileDrop(selectedDropDeviceId, file.name, fmtBytes(payload.length), payload);
  };

  const handleRealFileSelect = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const f = files[0];
    if (f.size > 12 * 1024 * 1024) {
      onNotify('演示预览单文件上限 12 MB（原生客户端无限制）');
      return;
    }
    const buf = new Uint8Array(await f.arrayBuffer());
    onSimulateFileDrop(selectedDropDeviceId, f.name, fmtBytes(buf.length), buf);
  };

  return (
    <>
      <aside className="edge-rail" aria-label="右侧极简抽屉触发条">
        <button
          type="button"
          className={`edge-tab-btn ${activeTab === 'network' ? 'active' : ''}`}
          onClick={() => onChangeTab(activeTab === 'network' ? null : 'network')}
          title="双模式网络栈与端口直达"
        >
          <Network size={13} strokeWidth={1.6} />
          <span className="edge-tab-label">网络栈</span>
        </button>

        <button
          type="button"
          className={`edge-tab-btn ${activeTab === 'drop' ? 'active' : ''}`}
          onClick={() => onChangeTab(activeTab === 'drop' ? null : 'drop')}
          title="P2P 加密文件闪传托盘"
        >
          <Send size={13} strokeWidth={1.6} />
          <span className="edge-tab-label">闪传</span>
        </button>
      </aside>

      {activeTab === 'network' && (
        <section className="edge-drawer" role="dialog" aria-label="双模式网络栈与本地端口隧道">
          <header className="drawer-header">
            <div className="drawer-title">
              <Layers size={14} strokeWidth={1.6} />
              <span>双模式组网与端口直达</span>
            </div>
            <button
              type="button"
              className="group-toggle"
              onClick={() => onChangeTab(null)}
              aria-label="收起抽屉"
            >
              <X size={14} />
            </button>
          </header>

          <div className="drawer-body">
            <div>
              <div className="drawer-section-label">组网运行模式</div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <button
                  type="button"
                  className={`mode-option ${networkMode === 'driverless_tunnel' ? 'selected' : ''}`}
                  onClick={() => onChangeNetworkMode('driverless_tunnel')}
                >
                  <div className="mode-option-head">
                    <span>免驱动应用层加密直连</span>
                    <span className="mono" style={{ fontSize: 10.5, color: '#8fb67a' }}>
                      {networkMode === 'driverless_tunnel' ? '● 当前启用' : '默认推荐'}
                    </span>
                  </div>
                  <p className="mode-option-desc">
                    零管理员权限、零虚拟网卡安装弹窗。通过纯用户态 Noise_IK + ChaCha20-Poly1305 承载控屏、SSH、闪传及真实本地 TCP 端口映射。
                  </p>
                </button>

                <button
                  type="button"
                  className={`mode-option ${networkMode === 'virtual_lan_tun' ? 'selected' : ''}`}
                  onClick={() => onChangeNetworkMode('virtual_lan_tun')}
                >
                  <div className="mode-option-head">
                    <span>全局虚拟局域网 (TUN)</span>
                    <span
                      className="mono"
                      style={{
                        fontSize: 10.5,
                        color: networkMode === 'virtual_lan_tun' ? '#8fb67a' : '#8e929b',
                      }}
                    >
                      {networkMode === 'virtual_lan_tun' ? '● TUN 已启用' : '100.64.x.x'}
                    </span>
                  </div>
                  <p className="mode-option-desc">
                    {tunSummary ??
                      '加载 Wintun / BoringTun 虚拟网卡。直接用资源管理器访问 \\\\100.64.0.2 或原生 RDP/数据库客户端直连。'}
                  </p>
                </button>
              </div>
            </div>

            <div className="tunnel-row">
              <div className="tunnel-row-info">
                <div className="tunnel-row-name">MagicDNS 内网域名解析</div>
                <div className="tunnel-row-route mono">*.tether.lan → 100.64.0.0/10</div>
              </div>
              <button
                type="button"
                className={`switch-pill ${magicDnsEnabled ? 'on' : ''}`}
                onClick={onToggleMagicDns}
                aria-label="切换 MagicDNS"
              >
                <div className="switch-thumb" />
              </button>
            </div>

            <div>
              <div className="drawer-section-label">一键本地端口直达（实机开启真实加密 TCP 监听）</div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {allServices.map(({ device, service }) => (
                  <div key={service.id} className="tunnel-row">
                    <div className="tunnel-row-info">
                      <div className="tunnel-row-name">
                        {service.name}{' '}
                        {device.isLive && (
                          <span className="mono" style={{ fontSize: 10, color: '#8fb67a' }}>
                            [实机隧道]
                          </span>
                        )}
                      </div>
                      <div className="tunnel-row-route mono">
                        {device.hostname}:{service.remotePort} → 127.0.0.1:{service.localPort}
                      </div>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      {service.active && (
                        <button
                          type="button"
                          className="group-toggle"
                          title={`打开 http://127.0.0.1:${service.localPort}`}
                          onClick={() => {
                            if (device.isLive) {
                              window.open(`http://127.0.0.1:${service.localPort}`, '_blank', 'noopener');
                            }
                            onNotify(
                              `已通过端到端加密隧道打开 ${service.name} (127.0.0.1:${service.localPort})`,
                            );
                          }}
                        >
                          <ExternalLink size={12.5} />
                        </button>
                      )}
                      <button
                        type="button"
                        className={`switch-pill ${service.active ? 'on' : ''}`}
                        onClick={() => onToggleServiceTunnel(device.id, service.id)}
                        aria-label={`切换 ${service.name} 隧道`}
                      >
                        <div className="switch-thumb" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        </section>
      )}

      {activeTab === 'drop' && (
        <section className="edge-drawer" role="dialog" aria-label="P2P 加密文件闪传托盘">
          <header className="drawer-header">
            <div className="drawer-title">
              <Send size={14} strokeWidth={1.6} />
              <span>端到端文件闪传</span>
            </div>
            <button
              type="button"
              className="group-toggle"
              onClick={() => onChangeTab(null)}
              aria-label="收起闪传托盘"
            >
              <X size={14} />
            </button>
          </header>

          <div className="drawer-body">
            <div>
              <div className="drawer-section-label">投送目标设备</div>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
                {onlineDevices.slice(0, 6).map((dev) => (
                  <button
                    key={dev.id}
                    type="button"
                    className={`filter-pill ${selectedDropDeviceId === dev.id ? 'active' : ''}`}
                    style={{ border: '1px solid rgba(255,255,255,0.07)' }}
                    onClick={() => onSelectDropDevice(dev.id)}
                  >
                    {dev.isLive ? `● ${dev.name}` : dev.name}
                  </button>
                ))}
              </div>
            </div>

            <div
              className="dropzone-box"
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                void handleRealFileSelect(e.dataTransfer.files);
              }}
            >
              <Upload size={18} strokeWidth={1.5} style={{ color: '#8e929b' }} />
              <div style={{ fontSize: 12, color: '#eceef2' }}>
                {selectedDevice?.isLive
                  ? '拖放真实本地文件直传实机节点（写入对端磁盘 + BLAKE3 验签）'
                  : '拖拽任意大文件直传私网设备'}
              </div>
              <div style={{ fontSize: 11, color: '#6b6f78' }}>
                ChaCha20-Poly1305 分块加密 · BLAKE3 校验 · 不经云盘限速
              </div>
              <input
                ref={fileInputRef}
                type="file"
                style={{ display: 'none' }}
                onChange={(e) => {
                  void handleRealFileSelect(e.target.files);
                  e.target.value = '';
                }}
              />
              <div style={{ display: 'flex', gap: 7, marginTop: 2 }}>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => fileInputRef.current?.click()}
                >
                  <FolderUp size={13} />
                  <span>选择本地文件</span>
                </button>
                <button type="button" className="subtle-btn" onClick={handleQuickDrop}>
                  <ArrowUpRight size={13} />
                  <span>{selectedDevice?.isLive ? '实机测试传文件' : '模拟投送'}</span>
                </button>
              </div>
            </div>

            <div>
              <div className="drawer-section-label">加密传输记录</div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {transfers.map((job) => (
                  <div key={job.id} className="transfer-item">
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        gap: 8,
                      }}
                    >
                      <span
                        style={{
                          fontSize: 12,
                          color: '#eceef2',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {job.fileName}
                      </span>
                      <span className="mono" style={{ fontSize: 10.5, color: '#8e929b' }}>
                        {job.sizeLabel}
                      </span>
                    </div>
                    <div
                      style={{
                        marginTop: 4,
                        display: 'flex',
                        justifyContent: 'space-between',
                        fontSize: 10.5,
                        color: '#6b6f78',
                      }}
                    >
                      <span>
                        → {job.targetDeviceName} · {job.via}
                      </span>
                      <span className="mono" style={{ color: '#8fb67a' }}>
                        {job.status === 'verified' ? (
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
                            <CheckCircle2 size={10.5} /> {job.blake3Hash}
                          </span>
                        ) : (
                          `${job.progress}% · ${job.speedLabel}`
                        )}
                      </span>
                    </div>
                    {job.savedPath && (
                      <div
                        className="mono"
                        style={{
                          marginTop: 4,
                          fontSize: 10,
                          color: '#6b6f78',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={job.savedPath}
                      >
                        已落盘: {job.savedPath}
                      </div>
                    )}
                    {job.status === 'transferring' && (
                      <div className="progress-track">
                        <div className="progress-fill" style={{ width: `${job.progress}%` }} />
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </div>
          </div>
        </section>
      )}
    </>
  );
};
