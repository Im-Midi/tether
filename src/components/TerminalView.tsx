import React, { useEffect, useRef, useState } from 'react';
import { Lock, Minimize2, Monitor, X } from 'lucide-react';
import { DeviceNode } from '../types/mesh';
import { execLiveTerminal } from '../utils/liveEngine';

interface TerminalViewProps {
  device: DeviceNode;
  onMinimize: () => void;
  onDisconnect: () => void;
  onSwitchToDesktop: () => void;
}

interface TermLine {
  text: string;
  tone?: 'cmd' | 'muted' | 'sage' | 'amber';
}

export const TerminalView: React.FC<TerminalViewProps> = ({
  device,
  onMinimize,
  onDisconnect,
  onSwitchToDesktop,
}) => {
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [remoteCwd, setRemoteCwd] = useState('~');
  const sessionIdRef = useRef(`term-${device.id}-${Date.now()}`);

  const [lines, setLines] = useState<TermLine[]>(() =>
    device.isLive
      ? [
          {
            text: `Tether LIVE Encrypted Shell · 已通过真实 ${device.path === 'p2p_direct' ? 'P2P 直连' : '零知盲中继'} 接入 ${device.hostname} (${device.virtualIp})`,
            tone: 'sage',
          },
          {
            text: `无需公网 22 端口 · 密钥协商: ${device.cipher} · 对端指纹: ${device.peerPubKey}`,
            tone: 'muted',
          },
          {
            text: `实机通道已就绪 — 可直接执行真实系统命令（如 whoami / Get-Date / hostname / dir / cd）。`,
            tone: 'muted',
          },
        ]
      : [
          {
            text: `Tether Encrypted PTY · 已通过 ${device.path === 'p2p_direct' ? 'P2P 直连' : '零知盲中继'} 接入 ${device.hostname} (${device.virtualIp})`,
            tone: 'sage',
          },
          {
            text: `无需开放公网 22 端口 · 密钥协商: ${device.cipher}`,
            tone: 'muted',
          },
          {
            text: `输入 help 查看演示命令（实机 LIVE 节点支持真实 PowerShell/Bash 执行）。`,
            tone: 'muted',
          },
        ],
  );

  const inputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, [device.id]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [lines]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onMinimize();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        setLines([]);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onMinimize]);

  const runCommand = async (raw: string) => {
    const cmd = raw.trim();
    if (!cmd || busy) return;

    const lower = cmd.toLowerCase();
    if (lower === 'clear' || lower === 'cls') {
      setLines([]);
      return;
    }
    if (lower === 'exit') {
      onDisconnect();
      return;
    }

    const promptPrefix = `lin@${device.hostname}:${remoteCwd} $ ${cmd}`;

    if (device.isLive) {
      setLines((prev) => [...prev, { text: promptPrefix, tone: 'cmd' }]);
      setBusy(true);
      try {
        const res = await execLiveTerminal(device.id, sessionIdRef.current, cmd);
        setRemoteCwd(res.cwd);
        const added: TermLine[] = [];
        if (res.stdout) {
          added.push({ text: res.stdout });
        }
        if (res.stderr) {
          added.push({ text: res.stderr, tone: 'amber' });
        }
        if (!res.stdout && !res.stderr) {
          added.push({
            text: `(exit ${res.exit_code} · via ${res.via === 'p2p_direct' ? 'P2P 直连 E2EE' : '盲中继 E2EE'})`,
            tone: 'muted',
          });
        }
        setLines((prev) => [...prev, ...added]);
      } catch (err) {
        setLines((prev) => [
          ...prev,
          { text: `E2EE 执行错误: ${String(err)}`, tone: 'amber' },
        ]);
      } finally {
        setBusy(false);
        window.setTimeout(() => inputRef.current?.focus(), 20);
      }
      return;
    }

    // Fallback interactive simulation for showcase topology nodes
    const next: TermLine[] = [{ text: promptPrefix, tone: 'cmd' }];
    if (lower === 'help') {
      next.push(
        { text: '可用演示命令：', tone: 'muted' },
        { text: '  tether status      查看当前节点加密组网与对等连接表' },
        { text: '  ping 100.64.0.2    测试私网到群晖 NAS 的点对点延迟' },
        { text: '  docker ps          查看节点容器状态' },
        { text: '  df -h              查看磁盘与存储池空间' },
        { text: '  uname -a           查看系统内核信息' },
        { text: '  clear / exit       清屏或退出终端' },
      );
    } else if (lower === 'tether status') {
      next.push(
        { text: `Node: ${device.hostname} (${device.virtualIp} / ${device.magicDns})`, tone: 'sage' },
        { text: `PubKey: ${device.peerPubKey}` },
        { text: `Transport: ${device.endpoint} · RTT ${device.latencyMs ?? 12} ms` },
        { text: 'Private Key: Sealed locally (0 bytes synced to control plane)', tone: 'sage' },
      );
    } else if (lower.startsWith('ping')) {
      const target = cmd.split(/\s+/)[1] || '100.64.0.2';
      next.push(
        { text: `PING ${target} over Tether Noise_IK/ChaCha20:` },
        { text: `64 bytes from ${target}: seq=1 path=P2P-Direct rtt=2.14 ms`, tone: 'sage' },
        { text: `64 bytes from ${target}: seq=2 path=P2P-Direct rtt=2.08 ms`, tone: 'sage' },
      );
    } else if (lower === 'docker ps') {
      next.push(
        { text: 'CONTAINER ID   IMAGE                      STATUS          PORTS', tone: 'muted' },
        { text: '8a91c0d4211f   ghcr.io/tether/tetherd     Up 24 days      udp/51820 (mesh)' },
        { text: '4e12f9b8103a   postgres:16-alpine         Up 18 days      100.64.0.31:5432' },
      );
    } else if (lower === 'df -h') {
      next.push(
        { text: 'Filesystem      Size  Used Avail Use% Mounted on', tone: 'muted' },
        { text: '/dev/nvme0n1p2  500G  112G  363G  24% /' },
        { text: '/dev/md2         44T   28T   16T  64% /volume1' },
      );
    } else if (lower === 'uname -a') {
      next.push({ text: `${device.osLabel} (${device.hostname}) · Tether Mesh Node Ready` });
    } else {
      next.push({
        text: `simulated shell — 输入 "help" 或切到带 LIVE 标识的实机节点执行真实系统命令`,
        tone: 'amber',
      });
    }

    setLines((prev) => [...prev, ...next]);
  };

  return (
    <section
      className="session-stage"
      style={{ background: 'var(--bg-canvas)' }}
      aria-label={`加密终端会话：${device.name}`}
    >
      {/* Floating compact HUD */}
      <div className="session-hud">
        <span className={`status-dot ${device.path === 'p2p_direct' ? 'direct' : 'relay'}`} />
        <span style={{ fontSize: 12.5, fontWeight: 500, color: '#eceef2' }}>{device.name}</span>
        <span className="mono" style={{ fontSize: 11, color: '#8e929b' }}>
          {device.isLive ? 'LIVE E2EE Shell' : 'SSH / PTY'} · {device.virtualIp} ·{' '}
          {device.latencyMs?.toFixed(1) ?? '1.2'} ms
        </span>

        <span className="dock-divider" />

        {device.supportsDesktop && (
          <button type="button" className="hud-btn" onClick={onSwitchToDesktop}>
            <Monitor size={12.5} />
            <span>切到控屏</span>
          </button>
        )}

        <button type="button" className="hud-btn" onClick={onMinimize}>
          <Minimize2 size={12.5} />
          <span>挂起</span>
        </button>

        <button type="button" className="hud-btn danger" onClick={onDisconnect}>
          <X size={13} />
          <span>断开</span>
        </button>
      </div>

      {/* Incipit-inspired centered calm writing/terminal column */}
      <div className="terminal-canvas" onClick={() => inputRef.current?.focus()}>
        <div className="terminal-column">
          <div className="terminal-heading">
            <div>
              <h2 style={{ fontSize: 18, fontWeight: 500, letterSpacing: '-0.02em', color: '#eceef2' }}>
                # {device.hostname}
              </h2>
              <div style={{ marginTop: 3, fontSize: 12, color: '#6b6f78' }}>
                {device.osLabel} · {device.magicDns}
              </div>
            </div>
            <div
              className="mono"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                fontSize: 11,
                color: '#8fb67a',
              }}
            >
              <Lock size={11.5} />
              <span>{device.isLive ? '实机 ChaCha20 加密 Shell' : 'E2EE PTY · 无公网 22 端口'}</span>
            </div>
          </div>

          <div ref={scrollRef} className="terminal-output">
            {lines.map((line, idx) => (
              <div
                key={idx}
                className={
                  line.tone === 'cmd'
                    ? 'term-line-cmd'
                    : line.tone === 'muted'
                      ? 'term-line-muted'
                      : line.tone === 'sage'
                        ? 'term-line-sage'
                        : line.tone === 'amber'
                          ? 'term-line-amber'
                          : undefined
                }
                style={{ whiteSpace: 'pre-wrap' }}
              >
                {line.text}
              </div>
            ))}
          </div>

          <div className="term-quick-chips">
            {(device.isLive
              ? ['whoami', 'hostname', 'Get-Date', 'ipconfig', 'dir']
              : ['help', 'tether status', 'ping 100.64.0.2', 'docker ps', 'df -h']
            ).map((cmd) => (
              <button
                key={cmd}
                type="button"
                className="term-chip mono"
                disabled={busy}
                onClick={() => void runCommand(cmd)}
              >
                {cmd}
              </button>
            ))}
          </div>

          <form
            className="terminal-input-row"
            onSubmit={(e) => {
              e.preventDefault();
              const val = input;
              setInput('');
              void runCommand(val);
            }}
          >
            <span className="terminal-prompt">
              lin@{device.hostname}:{remoteCwd.length > 26 ? `…${remoteCwd.slice(-24)}` : remoteCwd} $
            </span>
            <input
              ref={inputRef}
              className="terminal-input"
              value={input}
              disabled={busy}
              onChange={(e) => setInput(e.target.value)}
              placeholder={
                busy
                  ? '正在通过加密通道执行…'
                  : device.isLive
                    ? '输入真实系统命令（如 whoami / Get-Date / hostname / dir）…'
                    : '输入命令（试试 tether status 或 ping 100.64.0.2）…'
              }
              spellCheck={false}
            />
          </form>

          <div className="terminal-footer-hints">
            <span>端到端加密通道直达 · 零跳板机配置</span>
            <span style={{ display: 'inline-flex', gap: 6 }}>
              <span className="kbd-hint mono">Ctrl+L 清屏</span>
              <span className="kbd-hint mono">Esc 挂起</span>
            </span>
          </div>
        </div>
      </div>
    </section>
  );
};
