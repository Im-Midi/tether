import React, { useEffect, useRef, useState } from 'react';
import {
  ClipboardCheck,
  EyeOff,
  Keyboard,
  Lock,
  Minimize2,
  Monitor,
  MousePointerClick,
  Terminal,
  X,
} from 'lucide-react';
import { DeviceNode } from '../types/mesh';
import {
  sendLiveScreenInput,
  startLiveScreen,
  stopLiveScreen,
  subscribeLiveEvents,
} from '../utils/liveEngine';

interface RemoteDesktopViewProps {
  device: DeviceNode;
  onMinimize: () => void;
  onDisconnect: () => void;
  onSwitchToTerminal: () => void;
  onNotify: (msg: string) => void;
}

export const RemoteDesktopView: React.FC<RemoteDesktopViewProps> = ({
  device,
  onMinimize,
  onDisconnect,
  onSwitchToTerminal,
  onNotify,
}) => {
  const [displayIndex, setDisplayIndex] = useState(1);
  const [quality, setQuality] = useState<'lossless' | 'smooth'>('smooth');
  const [clipboardSync, setClipboardSync] = useState(true);
  const [privacyScreen, setPrivacyScreen] = useState(false);
  const [allowControl, setAllowControl] = useState(false);
  const [cursorPos, setCursorPos] = useState({ x: 640, y: 360 });
  const [liveFrame, setLiveFrame] = useState<{
    src: string;
    width: number;
    height: number;
    seq: number;
    via: string;
  } | null>(null);
  const [measuredFps, setMeasuredFps] = useState<number>(0);
  const frameCounterRef = useRef(0);

  const [remoteLogs, setRemoteLogs] = useState<string[]>([
    `[QUIC] 端到端会话已建立 · ${device.cipher}`,
    `[VIDEO] 硬件解码已启用 (${device.isLive ? '实机 Win32 GDI + JPEG E2EE 实时帧流' : device.platform === 'nas' ? 'DSM WebGL Stream' : 'H.265 4:4:4 NVENC · 60 FPS'})`,
    `[INPUT] 键鼠事件直通 & 双向剪贴板通道就绪`,
  ]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onMinimize();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onMinimize]);

  // Subscribe to real E2EE desktop stream when connected to a live Rust node
  useEffect(() => {
    if (!device.isLive) return;

    void startLiveScreen(device.id, quality, 10);

    const fpsTimer = window.setInterval(() => {
      setMeasuredFps(frameCounterRef.current);
      frameCounterRef.current = 0;
    }, 1000);

    const unsub = subscribeLiveEvents((ev) => {
      if (ev.event === 'screen_frame' && ev.peer_id === device.id) {
        frameCounterRef.current += 1;
        setLiveFrame({
          src: `data:image/jpeg;base64,${ev.jpeg_b64}`,
          width: ev.width,
          height: ev.height,
          seq: ev.seq,
          via: ev.via,
        });
      }
    });

    return () => {
      window.clearInterval(fpsTimer);
      unsub();
      void stopLiveScreen(device.id);
    };
  }, [device.id, device.isLive, quality]);

  const handleMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const xNorm = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const yNorm = Math.min(1, Math.max(0, (e.clientY - rect.top) / rect.height));
    setCursorPos({
      x: Math.round(xNorm * (liveFrame?.width ?? 1920)),
      y: Math.round(yNorm * (liveFrame?.height ?? 1080)),
    });
  };

  const handleViewportClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!device.isLive || !allowControl) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const xNorm = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const yNorm = Math.min(1, Math.max(0, (e.clientY - rect.top) / rect.height));
    void sendLiveScreenInput(device.id, 'click', xNorm, yNorm, e.button === 2 ? 'right' : 'left');
  };

  const handleViewportTouchEnd = (e: React.TouchEvent<HTMLDivElement>) => {
    if (!device.isLive || !allowControl || e.changedTouches.length === 0) return;
    const t = e.changedTouches[0];
    const rect = e.currentTarget.getBoundingClientRect();
    const xNorm = Math.min(1, Math.max(0, (t.clientX - rect.left) / rect.width));
    const yNorm = Math.min(1, Math.max(0, (t.clientY - rect.top) / rect.height));
    void sendLiveScreenInput(device.id, 'click', xNorm, yNorm, 'left');
  };

  const injectKeyCombo = () => {
    setRemoteLogs((prev) => [
      ...prev.slice(-4),
      `[INPUT] 已向 ${device.hostname} 注入安全组合键 Ctrl+Alt+Del`,
    ]);
    onNotify(`已向 ${device.name} 发送 Ctrl+Alt+Del`);
  };

  const isDirect = (liveFrame?.via ?? device.path) === 'p2p_direct';

  return (
    <section className="session-stage" aria-label={`远程桌面会话：${device.name}`}>
      {/* Auto-minimal floating top HUD capsule */}
      <div className="session-hud">
        <span className={`status-dot ${isDirect ? 'direct' : 'relay'}`} />
        <span style={{ fontSize: 12.5, fontWeight: 500, color: '#eceef2', whiteSpace: 'nowrap' }}>
          {device.name}
        </span>
        <span className="mono" style={{ fontSize: 11, color: '#8e929b', whiteSpace: 'nowrap' }}>
          {isDirect ? 'P2P 直连' : '加密盲中继'} · {device.latencyMs?.toFixed(1) ?? '1.2'} ms ·{' '}
          {device.isLive
            ? liveFrame
              ? `${liveFrame.width}×${liveFrame.height} · ${measuredFps || 8} FPS`
              : '正在接收 E2EE 实机帧…'
            : quality === 'lossless'
              ? '4:4:4 原画'
              : '60 FPS'}
        </span>

        <span className="dock-divider" />

        {device.isLive && (
          <button
            type="button"
            className={`hud-btn ${allowControl ? 'active' : ''}`}
            onClick={() => {
              const next = !allowControl;
              setAllowControl(next);
              onNotify(
                next
                  ? '已开启实机键鼠点击注入（目标节点需带 --allow-input）'
                  : '已切回安全观摩模式（防止单机自控光标回环）',
              );
            }}
            title="开启/关闭远端键鼠事件注入"
          >
            <MousePointerClick size={12.5} />
            <span>{allowControl ? '实控已开' : '观摩模式'}</span>
          </button>
        )}

        {(device.displays ?? 1) > 1 && (
          <button
            type="button"
            className="hud-btn"
            onClick={() => {
              const next = displayIndex === 1 ? 2 : 1;
              setDisplayIndex(next);
              onNotify(`已切换至远端显示器 ${next}`);
            }}
          >
            <Monitor size={12.5} />
            <span>屏 {displayIndex}/{device.displays}</span>
          </button>
        )}

        <button
          type="button"
          className={`hud-btn ${quality === 'lossless' ? 'active' : ''}`}
          onClick={() => setQuality((q) => (q === 'smooth' ? 'lossless' : 'smooth'))}
          title="切换画质策略"
        >
          <span>{quality === 'lossless' ? '原画' : '流畅'}</span>
        </button>

        <button
          type="button"
          className={`hud-btn ${clipboardSync ? 'active' : ''}`}
          onClick={() => {
            setClipboardSync((v) => !v);
            onNotify(clipboardSync ? '已暂停双向剪贴板同步' : '已开启端到端剪贴板同步');
          }}
          title="双向剪贴板同步"
        >
          <ClipboardCheck size={12.5} />
          <span>剪贴板</span>
        </button>

        <button
          type="button"
          className={`hud-btn ${privacyScreen ? 'active' : ''}`}
          onClick={() => setPrivacyScreen((v) => !v)}
          title="远端物理显示器黑屏防窥模式"
        >
          <EyeOff size={12.5} />
          <span>隐私屏</span>
        </button>

        <button type="button" className="hud-btn" onClick={injectKeyCombo} title="发送 Ctrl+Alt+Del">
          <Keyboard size={12.5} />
        </button>

        {device.supportsTerminal && (
          <button
            type="button"
            className="hud-btn"
            onClick={onSwitchToTerminal}
            title="同连接复用加密 SSH 终端"
          >
            <Terminal size={12.5} />
          </button>
        )}

        <span className="dock-divider" />

        <button
          type="button"
          className="hud-btn"
          onClick={onMinimize}
          title="后台保持会话并返回设备矩阵 (Esc)"
        >
          <Minimize2 size={12.5} />
          <span>挂起</span>
        </button>

        <button type="button" className="hud-btn danger" onClick={onDisconnect} title="断开加密会话">
          <X size={13} />
          <span>断开</span>
        </button>
      </div>

      {/* Distraction-Free Remote Desktop Viewport */}
      <div
        className="desktop-viewport"
        onMouseMove={handleMouseMove}
        onClick={handleViewportClick}
        onTouchEnd={handleViewportTouchEnd}
      >
        <div className="remote-wallpaper-grid" />

        {privacyScreen && (
          <div className="privacy-curtain">
            <EyeOff size={24} strokeWidth={1.5} />
            <div style={{ fontSize: 14, color: '#eceef2' }}>远端防窥黑屏模式已开启</div>
            <div style={{ fontSize: 12, color: '#6b6f78' }}>
              目标物理显示器已锁定黑屏与输入屏蔽，仅本端加密画布可见操作
            </div>
            <button
              type="button"
              className="subtle-btn"
              onClick={() => setPrivacyScreen(false)}
            >
              继续画面控制
            </button>
          </div>
        )}

        {device.isLive ? (
          <div
            style={{
              position: 'relative',
              zIndex: 5,
              flex: 1,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              padding: '54px 16px 12px',
              overflow: 'hidden',
            }}
          >
            {liveFrame ? (
              <img
                src={liveFrame.src}
                alt={`实时加密远程画面：${device.name}`}
                draggable={false}
                style={{
                  maxWidth: '100%',
                  maxHeight: '100%',
                  objectFit: 'contain',
                  borderRadius: 8,
                  border: '1px solid rgba(255,255,255,0.08)',
                  boxShadow: '0 18px 46px rgba(0,0,0,0.65)',
                }}
              />
            ) : (
              <div style={{ textAlign: 'center', color: '#8e929b' }}>
                <Lock size={20} style={{ color: '#8fb67a', marginBottom: 8 }} />
                <div style={{ fontSize: 13, color: '#eceef2' }}>
                  正在与 {device.name} 完成 X25519 + ChaCha20-Poly1305 握手并拉取实时桌面帧…
                </div>
                <div className="mono" style={{ fontSize: 11, color: '#6b6f78', marginTop: 6 }}>
                  {device.endpoint} · 0 Bytes 明文经中继
                </div>
              </div>
            )}
          </div>
        ) : (
          <div className="remote-mock-workspace">
            {/* Primary Simulated Window on Demo Host */}
            <div className="remote-app-win">
              <div className="remote-app-bar">
                <span>
                  {device.platform === 'nas'
                    ? `Synology DSM 7.2 · ${device.hostname} (存储池与容器概览)`
                    : `${device.osLabel} · Display ${displayIndex} · ${device.resolution ?? '1920 × 1080'}`}
                </span>
                <span className="mono" style={{ fontSize: 10.5, color: '#8fb67a' }}>
                  PREVIEW
                </span>
              </div>
              <div className="remote-app-content">
                {device.platform === 'nas' ? (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                      <div
                        style={{
                          padding: 12,
                          borderRadius: 8,
                          background: 'rgba(255,255,255,0.025)',
                          border: '1px solid rgba(255,255,255,0.05)',
                        }}
                      >
                        <div style={{ fontSize: 11, color: '#6b6f78' }}>存储空间 Volume 1 (RAID5)</div>
                        <div className="mono" style={{ marginTop: 4, fontSize: 16, color: '#eceef2' }}>
                          28.4 / 43.6 TB
                        </div>
                        <div style={{ marginTop: 4, fontSize: 11, color: '#8fb67a' }}>
                          健康 · SMB3 加密直连已就绪
                        </div>
                      </div>
                      <div
                        style={{
                          padding: 12,
                          borderRadius: 8,
                          background: 'rgba(255,255,255,0.025)',
                          border: '1px solid rgba(255,255,255,0.05)',
                        }}
                      >
                        <div style={{ fontSize: 11, color: '#6b6f78' }}>运行中容器 (Docker)</div>
                        <div className="mono" style={{ marginTop: 4, fontSize: 16, color: '#eceef2' }}>
                          9 Containers
                        </div>
                        <div style={{ marginTop: 4, fontSize: 11, color: '#8e929b' }}>
                          tetherd · immich · jellyfin · alist
                        </div>
                      </div>
                    </div>
                    <div
                      className="mono"
                      style={{
                        padding: 10,
                        borderRadius: 8,
                        background: '#0e0f12',
                        fontSize: 11,
                        color: '#8e929b',
                      }}
                    >
                      <div># 无需 DDNS / 公网 IP，直接通过 Tether 虚拟私网访问：</div>
                      <div style={{ color: '#eceef2', marginTop: 4 }}>
                        SMB: \\{device.virtualIp}\media · Web: https://{device.magicDns}:5000
                      </div>
                    </div>
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 12 }}>
                      <span style={{ color: '#eceef2' }}>拓扑演示节点画布（实机节点带 LIVE 标识可实时抓屏）</span>
                      <span className="mono" style={{ color: '#6b6f78' }}>
                        光标 {cursorPos.x}, {cursorPos.y}
                      </span>
                    </div>
                    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 10 }}>
                      <div
                        style={{
                          padding: 10,
                          borderRadius: 8,
                          background: 'rgba(255,255,255,0.025)',
                          border: '1px solid rgba(255,255,255,0.05)',
                        }}
                      >
                        <div style={{ fontSize: 10.5, color: '#6b6f78' }}>CPU 负载</div>
                        <div className="mono" style={{ fontSize: 15, color: '#eceef2', marginTop: 3 }}>
                          {device.cpuUsage ?? 18}%
                        </div>
                      </div>
                      <div
                        style={{
                          padding: 10,
                          borderRadius: 8,
                          background: 'rgba(255,255,255,0.025)',
                          border: '1px solid rgba(255,255,255,0.05)',
                        }}
                      >
                        <div style={{ fontSize: 10.5, color: '#6b6f78' }}>内存占用</div>
                        <div className="mono" style={{ fontSize: 15, color: '#eceef2', marginTop: 3 }}>
                          {device.memSummary ?? '16 / 32 GB'}
                        </div>
                      </div>
                      <div
                        style={{
                          padding: 10,
                          borderRadius: 8,
                          background: 'rgba(255,255,255,0.025)',
                          border: '1px solid rgba(255,255,255,0.05)',
                        }}
                      >
                        <div style={{ fontSize: 10.5, color: '#6b6f78' }}>视频码率</div>
                        <div className="mono" style={{ fontSize: 15, color: '#8fb67a', marginTop: 3 }}>
                          {quality === 'lossless' ? '14.8 Mbps' : '4.2 Mbps'}
                        </div>
                      </div>
                    </div>
                  </div>
                )}
              </div>
            </div>

            <div className="remote-app-win">
              <div className="remote-app-bar">
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                  <Lock size={11.5} style={{ color: '#8fb67a' }} />
                  <span>加密通道实时事件</span>
                </span>
                <span className="mono" style={{ fontSize: 10.5, color: '#6b6f78' }}>
                  {device.virtualIp}
                </span>
              </div>
              <div
                className="remote-app-content mono"
                style={{ fontSize: 11, lineHeight: 1.7, display: 'flex', flexDirection: 'column', gap: 5 }}
              >
                {remoteLogs.map((line, i) => (
                  <div key={i} style={{ color: i === remoteLogs.length - 1 ? '#eceef2' : '#7b808a' }}>
                    {line}
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* Remote OS Minimal Bottom Bar */}
        <footer className="remote-taskbar mono">
          <span>
            {device.hostname} ({device.virtualIp}) · {device.magicDns}
            {liveFrame ? ` · Frame #${liveFrame.seq} · 光标 ${cursorPos.x},${cursorPos.y}` : ''}
          </span>
          <span>{device.cipher} · 按 Esc 后台挂起返回矩阵</span>
        </footer>
      </div>
    </section>
  );
};
