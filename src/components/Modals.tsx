import React, { useState } from 'react';
import {
  Check,
  Copy,
  KeyRound,
  QrCode,
  Server,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import { KeyVaultInfo } from '../types/mesh';

interface AddDeviceModalProps {
  vault: KeyVaultInfo;
  defaultGroupLabel?: string;
  onClose: () => void;
  onAddSimulatedNode: (name: string, platform: 'windows' | 'macos' | 'linux' | 'nas') => void;
  onNotify: (msg: string) => void;
}

type JoinTab = 'desktop' | 'nas' | 'linux' | 'mobile' | 'assist';

export const AddDeviceModal: React.FC<AddDeviceModalProps> = ({
  vault,
  defaultGroupLabel,
  onClose,
  onAddSimulatedNode,
  onNotify,
}) => {
  const [tab, setTab] = useState<JoinTab>('nas');
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const copyText = (key: string, value: string) => {
    void navigator.clipboard?.writeText(value);
    setCopiedKey(key);
    onNotify('已复制到剪贴板');
    window.setTimeout(() => setCopiedKey(null), 1300);
  };

  const nasDockerCmd = `docker run -d --name tetherd --restart=always --net=host \\
  -v /volume1/docker/tether:/var/lib/tether \\
  -e TETHER_LOGIN_KEY="tskey-auth-9f8a4c21" \\
  ghcr.io/tether-mesh/tetherd:latest --advertise-routes=192.168.31.0/24`;

  const linuxCmd = `curl -fsSL https://get.tether.sh | sh && sudo tether up --ssh --no-public-port`;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-panel"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="登录即组网 · 添加新设备"
      >
        <header className="modal-header">
          <div>
            <h3 style={{ fontSize: 14, fontWeight: 500, color: '#eceef2' }}>
              登录即组网 · 接入新设备
            </h3>
            <p style={{ fontSize: 11.5, color: '#6b6f78', marginTop: 2 }}>
              无需公网 IP、端口映射或路由器设置 · 当前账号 {vault.accountEmail}
              {defaultGroupLabel ? ` · 目标分组 ${defaultGroupLabel}` : ''}
            </p>
          </div>
          <button type="button" className="group-toggle" onClick={onClose} aria-label="关闭弹窗">
            <X size={15} />
          </button>
        </header>

        <div className="modal-body">
          <div className="tab-strip">
            {(
              [
                ['nas', '群晖 / 飞牛 NAS'],
                ['linux', 'Linux 云服务器'],
                ['desktop', 'Win / macOS'],
                ['mobile', 'iOS / Android'],
                ['assist', '临时协助码'],
              ] as [JoinTab, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`tab-btn ${tab === id ? 'active' : ''}`}
                onClick={() => setTab(id)}
              >
                {label}
              </button>
            ))}
          </div>

          {tab === 'nas' && (
            <>
              <div style={{ fontSize: 12, color: '#8e929b', lineHeight: 1.6 }}>
                在群晖 Container Manager 或 SSH 中粘贴以下命令，自动拉起轻量无头守护进程{' '}
                <span className="mono" style={{ color: '#eceef2' }}>
                  tetherd
                </span>
                （内存 &lt; 25 MB），瞬间接入你的加密私网并可选暴露整个家庭子网。
              </div>
              <pre className="code-block">{nasDockerCmd}</pre>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => copyText('nas', nasDockerCmd)}
                >
                  {copiedKey === 'nas' ? <Check size={13} /> : <Copy size={13} />}
                  <span>{copiedKey === 'nas' ? '已复制命令' : '复制 Docker 命令'}</span>
                </button>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => {
                    onAddSimulatedNode('飞牛 fnOS 备份机', 'nas');
                    onClose();
                  }}
                >
                  <Sparkles size={13} />
                  <span>模拟新 NAS 立即上线</span>
                </button>
              </div>
            </>
          )}

          {tab === 'linux' && (
            <>
              <div style={{ fontSize: 12, color: '#8e929b', lineHeight: 1.6 }}>
                部署完成后，你可以在云厂商安全组彻底关闭公网 22 端口，仅保留私网端到端加密直连终端。
              </div>
              <pre className="code-block">{linuxCmd}</pre>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => copyText('linux', linuxCmd)}
                >
                  {copiedKey === 'linux' ? <Check size={13} /> : <Copy size={13} />}
                  <span>{copiedKey === 'linux' ? '已复制命令' : '复制安装脚本'}</span>
                </button>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => {
                    onAddSimulatedNode('腾讯云新加坡节点', 'linux');
                    onClose();
                  }}
                >
                  <Sparkles size={13} />
                  <span>模拟云服务器上线</span>
                </button>
              </div>
            </>
          )}

          {tab === 'desktop' && (
            <>
              <div style={{ fontSize: 12, color: '#8e929b', lineHeight: 1.6 }}>
                在另一台 Windows / macOS / Linux 桌面端安装 Tether 客户端并登录同一账号{' '}
                <span className="mono" style={{ color: '#eceef2' }}>
                  {vault.accountEmail}
                </span>
                ，本机自动生成私钥并完成点对点组网，零额外配置。
              </div>
              <div
                style={{
                  padding: 13,
                  borderRadius: 10,
                  background: '#111215',
                  border: '1px solid var(--border-hairline)',
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                }}
              >
                <div>
                  <div style={{ fontSize: 12.5, color: '#eceef2' }}>全平台单文件轻量客户端 (~6 MB)</div>
                  <div style={{ fontSize: 11, color: '#6b6f78', marginTop: 2 }}>
                    Windows x64/ARM64 · macOS Universal · Linux AppImage
                  </div>
                </div>
                <button
                  type="button"
                  className="subtle-btn"
                  onClick={() => {
                    onAddSimulatedNode('客厅 MacBook Air', 'macos');
                    onClose();
                  }}
                >
                  <Sparkles size={13} />
                  <span>模拟电脑接入</span>
                </button>
              </div>
            </>
          )}

          {tab === 'mobile' && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 16,
                padding: 14,
                borderRadius: 10,
                background: '#111215',
                border: '1px solid var(--border-hairline)',
              }}
            >
              <div
                style={{
                  width: 82,
                  height: 82,
                  borderRadius: 10,
                  background: '#1c1d22',
                  border: '1px solid rgba(255,255,255,0.09)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  flexShrink: 0,
                  color: '#eceef2',
                }}
              >
                <QrCode size={46} strokeWidth={1.3} />
              </div>
              <div style={{ fontSize: 12, color: '#8e929b', lineHeight: 1.6 }}>
                <div style={{ color: '#eceef2', fontWeight: 500, marginBottom: 4 }}>
                  手机端扫码免输密码进私网
                </div>
                出门在外用 5G 也能直接访问家里群晖相册、SMB 文件，或在 iPad 上极速控屏家里/公司电脑。
              </div>
            </div>
          )}

          {tab === 'assist' && (
            <>
              <div style={{ fontSize: 12, color: '#8e929b', lineHeight: 1.6 }}>
                类似 RustDesk 的临时远控模式：无需加入同一账号私网，对方在底部搜索框输入以下 9 位协助码即可发起单次 SPAKE2+ 端到端加密协助，断开即销毁会话密钥。
              </div>
              <div
                style={{
                  padding: 14,
                  borderRadius: 10,
                  background: '#101114',
                  border: '1px solid var(--border-card)',
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                }}
              >
                <div>
                  <div style={{ fontSize: 11, color: '#6b6f78' }}>本机临时协助码</div>
                  <div className="mono" style={{ fontSize: 20, color: '#eceef2', letterSpacing: '0.06em' }}>
                    {vault.assistCode}
                  </div>
                </div>
                <div style={{ textAlign: 'right' }}>
                  <div style={{ fontSize: 11, color: '#6b6f78' }}>一次性口令</div>
                  <div className="mono" style={{ fontSize: 14, color: '#8fb67a' }}>
                    {vault.assistPin}
                  </div>
                </div>
              </div>
              <button
                type="button"
                className="subtle-btn"
                onClick={() => copyText('assist', `Tether 协助码: ${vault.assistCode} 口令: ${vault.assistPin}`)}
              >
                <Copy size={13} />
                <span>复制协助码与一次性口令</span>
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
};

interface VaultModalProps {
  vault: KeyVaultInfo;
  deviceCount: number;
  onClose: () => void;
  onSaveCoordServer: (url: string, isSelfHosted: boolean) => void;
}

export const VaultModal: React.FC<VaultModalProps> = ({
  vault,
  deviceCount,
  onClose,
  onSaveCoordServer,
}) => {
  const [serverUrl, setServerUrl] = useState(vault.coordServerUrl);
  const [selfHosted, setSelfHosted] = useState(vault.isSelfHosted);

  const pct = Math.min(100, Math.round((deviceCount / vault.quotaLimit) * 100));

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-panel"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="本机零知识密钥保险箱与配额中心"
      >
        <header className="modal-header">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ShieldCheck size={16} strokeWidth={1.7} style={{ color: '#8fb67a' }} />
            <div>
              <h3 style={{ fontSize: 14, fontWeight: 500, color: '#eceef2' }}>
                零知识密钥保险箱与配额中心
              </h3>
              <p style={{ fontSize: 11.5, color: '#6b6f78', marginTop: 1 }}>
                私钥永不出本机 · 协调服与中继节点均无法窥探通信内容
              </p>
            </div>
          </div>
          <button type="button" className="group-toggle" onClick={onClose} aria-label="关闭弹窗">
            <X size={15} />
          </button>
        </header>

        <div className="modal-body">
          {/* Local Private Key Guarantee */}
          <div
            style={{
              padding: 13,
              borderRadius: 10,
              background: '#111215',
              border: '1px solid var(--border-hairline)',
              display: 'flex',
              flexDirection: 'column',
              gap: 8,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12.5, color: '#eceef2' }}>
              <KeyRound size={13.5} style={{ color: '#8fb67a' }} />
              <span>{vault.localDeviceName}</span>
              <span className="mono" style={{ marginLeft: 'auto', fontSize: 11, color: '#8fb67a' }}>
                {vault.localVirtualIp}
              </span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">本机公钥指纹</span>
              <span className="e2ee-kv-val mono">{vault.publicKeyFingerprint}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">私钥存储边界</span>
              <span className="e2ee-kv-val safe">{vault.privateKeyStorage}</span>
            </div>
            <div className="e2ee-kv">
              <span className="e2ee-kv-label">默认传输套件</span>
              <span className="e2ee-kv-val mono">{vault.transportAlgo}</span>
            </div>
          </div>

          {/* Personal 100-Device Free Quota */}
          <div
            style={{
              padding: 13,
              borderRadius: 10,
              background: '#111215',
              border: '1px solid var(--border-hairline)',
            }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 12 }}>
              <span style={{ color: '#eceef2' }}>个人免费版设备配额 ({vault.accountEmail})</span>
              <span className="mono" style={{ color: '#8fb67a' }}>
                {deviceCount} / {selfHosted ? '∞ (自托管)' : `${vault.quotaLimit} 台免费`}
              </span>
            </div>
            <div className="progress-track" style={{ marginTop: 9, height: 4 }}>
              <div className="progress-fill" style={{ width: `${selfHosted ? 10 : pct}%` }} />
            </div>
            <div style={{ marginTop: 7, fontSize: 11, color: '#6b6f78' }}>
              个人 100 台设备以内永久免费，全平台不限 P2P 直连带宽；也可随时切换开源自建协调与中继服务。
            </div>
          </div>

          {/* Open-Source Self-Hosted Control Plane Switch */}
          <div
            style={{
              padding: 13,
              borderRadius: 10,
              background: '#111215',
              border: '1px solid var(--border-hairline)',
              display: 'flex',
              flexDirection: 'column',
              gap: 9,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12, color: '#eceef2' }}>
                <Server size={13} style={{ color: '#8e929b' }} />
                <span>使用开源自建协调服务器 (tether-coord)</span>
              </span>
              <button
                type="button"
                className={`switch-pill ${selfHosted ? 'on' : ''}`}
                onClick={() => {
                  const next = !selfHosted;
                  setSelfHosted(next);
                  setServerUrl(next ? 'https://mesh.my-homelab.dev' : 'https://coord.tether.sh');
                }}
              >
                <div className="switch-thumb" />
              </button>
            </div>
            <input
              className="text-input mono"
              value={serverUrl}
              onChange={(e) => setServerUrl(e.target.value)}
              disabled={!selfHosted}
            />
            <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
              <button
                type="button"
                className="subtle-btn"
                onClick={() => {
                  onSaveCoordServer(serverUrl, selfHosted);
                  onClose();
                }}
              >
                <Check size={13} />
                <span>保存连接配置</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
