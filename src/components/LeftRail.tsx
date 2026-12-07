import React, { useState } from 'react';
import {
  LayoutGrid,
  Monitor,
  Terminal,
  ShieldCheck,
  Network,
  SlidersHorizontal,
} from 'lucide-react';
import { ActiveSession, DeviceGroup, DeviceNode, NetworkMode } from '../types/mesh';
import { handleWindowAction } from '../utils/tauriBridge';

interface LeftRailProps {
  groups: DeviceGroup[];
  devices: DeviceNode[];
  focusedGroupId: string | null;
  activeSessionId: string | null;
  sessions: ActiveSession[];
  networkMode: NetworkMode;
  onSelectMatrix: () => void;
  onJumpToGroup: (groupId: string) => void;
  onSelectSession: (sessionId: string) => void;
  onOpenVault: () => void;
  onToggleNetworkDrawer: () => void;
  onNotify: (msg: string) => void;
}

export const LeftRail: React.FC<LeftRailProps> = ({
  groups,
  devices,
  focusedGroupId,
  activeSessionId,
  sessions,
  networkMode,
  onSelectMatrix,
  onJumpToGroup,
  onSelectSession,
  onOpenVault,
  onToggleNetworkDrawer,
  onNotify,
}) => {
  const [hoveredGroupId, setHoveredGroupId] = useState<string | null>(null);

  return (
    <aside className="left-rail" aria-label="主导航导轨">
      {/* Subtle frameless window controls (echoing Incipit top-left traffic lights) */}
      <div className="window-dots" data-tauri-drag-region="false">
        <button
          type="button"
          className="window-dot close"
          title="关闭窗口"
          onClick={() => {
            void handleWindowAction('close');
            onNotify('桌面端窗口关闭指令（Tauri 原生模式下生效）');
          }}
        />
        <button
          type="button"
          className="window-dot min"
          title="最小化"
          onClick={() => {
            void handleWindowAction('minimize');
            onNotify('已最小化至系统托盘 · 加密私网后台保活');
          }}
        />
        <button
          type="button"
          className="window-dot max"
          title="最大化 / 还原"
          onClick={() => {
            void handleWindowAction('maximize');
          }}
        />
      </div>

      {/* Primary Matrix Home Button */}
      <div className="rail-tooltip-wrap">
        <button
          type="button"
          className={`rail-btn ${activeSessionId === null ? 'active' : ''}`}
          onClick={onSelectMatrix}
          aria-label="设备矩阵"
        >
          <LayoutGrid size={15} strokeWidth={1.6} />
        </button>
        <span className="rail-tooltip">设备矩阵</span>
      </div>

      {/* Signature Incipit Minimap Tick Bars */}
      <nav className="rail-minimap" aria-label="分组微缩导航">
        {groups.map((group) => {
          const groupDevices = devices.filter((d) => d.groupId === group.id);
          const onlineCount = groupDevices.filter((d) => d.path !== 'offline').length;
          const directCount = groupDevices.filter((d) => d.path === 'p2p_direct').length;
          const isHovered = hoveredGroupId === group.id;
          const isFocused = focusedGroupId === group.id && activeSessionId === null;

          return (
            <div
              key={group.id}
              className={`minimap-group ${isFocused ? 'active' : ''}`}
              onMouseEnter={() => setHoveredGroupId(group.id)}
              onMouseLeave={() => setHoveredGroupId(null)}
              onClick={() => onJumpToGroup(group.id)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') onJumpToGroup(group.id);
              }}
            >
              <span className="minimap-bar header" />
              {groupDevices.map((dev, idx) => {
                const width = idx % 2 === 0 ? 14 : 10;
                const barCls =
                  dev.path === 'p2p_direct'
                    ? 'direct'
                    : dev.path === 'derp_relay'
                      ? 'relay'
                      : 'offline';
                return (
                  <span
                    key={dev.id}
                    className={`minimap-bar ${barCls}`}
                    style={{ width: `${width}px` }}
                  />
                );
              })}

              {isHovered && (
                <div className="minimap-popover">
                  <div className="minimap-popover-title">
                    <span>{group.name}</span>
                    <span className="mono" style={{ fontSize: 11, color: '#8e929b' }}>
                      {onlineCount}/{groupDevices.length}
                    </span>
                  </div>
                  <div className="minimap-popover-meta">
                    {directCount === onlineCount && onlineCount > 0
                      ? '全部 P2P 点对点直连'
                      : `${directCount} 台直连 · ${onlineCount - directCount} 台盲中继`}
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </nav>

      {/* Active Background Sessions (minimized / running remote sessions) */}
      {sessions.length > 0 && (
        <div className="rail-sessions">
          {sessions.map((sess) => {
            const dev = devices.find((d) => d.id === sess.deviceId);
            if (!dev) return null;
            const isCurrent = activeSessionId === sess.id;
            return (
              <div key={sess.id} className="rail-tooltip-wrap">
                <button
                  type="button"
                  className={`rail-btn ${isCurrent ? 'active' : ''}`}
                  onClick={() => onSelectSession(sess.id)}
                  aria-label={`切换到 ${dev.name}`}
                >
                  {sess.type === 'desktop' ? (
                    <Monitor size={14} strokeWidth={1.6} />
                  ) : (
                    <Terminal size={14} strokeWidth={1.6} />
                  )}
                  <span className="rail-dot-badge live" />
                </button>
                <span className="rail-tooltip">
                  {dev.name} · {sess.type === 'desktop' ? '控屏中' : '终端中'}
                </span>
              </div>
            );
          })}
        </div>
      )}

      {/* Bottom Utility Cluster */}
      <div className="rail-bottom">
        <div className="rail-tooltip-wrap">
          <button
            type="button"
            className="rail-btn"
            onClick={onToggleNetworkDrawer}
            aria-label="双模式网络栈"
          >
            <Network size={15} strokeWidth={1.6} />
            {networkMode === 'virtual_lan_tun' && <span className="rail-dot-badge" />}
          </button>
          <span className="rail-tooltip">
            {networkMode === 'virtual_lan_tun'
              ? '虚拟局域网 TUN 已开启 (100.64.x.x)'
              : '免驱动应用层加密隧道（点击切换）'}
          </span>
        </div>

        <div className="rail-tooltip-wrap">
          <button
            type="button"
            className="rail-btn"
            onClick={onOpenVault}
            aria-label="本机密钥保险箱"
          >
            <ShieldCheck size={15} strokeWidth={1.6} />
          </button>
          <span className="rail-tooltip">本机私钥保险箱 · 100台免费配额</span>
        </div>

        <div className="rail-tooltip-wrap">
          <button
            type="button"
            className="rail-btn"
            onClick={onOpenVault}
            aria-label="偏好与自托管设置"
          >
            <SlidersHorizontal size={14} strokeWidth={1.6} />
          </button>
          <span className="rail-tooltip">自托管协调服务器与偏好</span>
        </div>
      </div>
    </aside>
  );
};
