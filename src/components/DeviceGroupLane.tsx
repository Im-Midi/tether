import React from 'react';
import {
  Briefcase,
  ChevronDown,
  ChevronRight,
  Cloud,
  Home,
  Plus,
} from 'lucide-react';
import { DeviceGroup, DeviceNode, NetworkMode } from '../types/mesh';
import { DeviceCard } from './DeviceCard';

interface DeviceGroupLaneProps {
  group: DeviceGroup;
  devices: DeviceNode[];
  collapsed: boolean;
  focused: boolean;
  networkMode: NetworkMode;
  openInspectorId: string | null;
  onToggleCollapse: (groupId: string) => void;
  onToggleInspector: (deviceId: string | null) => void;
  onOpenDesktop: (device: DeviceNode) => void;
  onOpenTerminal: (device: DeviceNode) => void;
  onOpenFileDrop: (device: DeviceNode) => void;
  onOpenPortTunnel: (device: DeviceNode) => void;
  onWakeDevice: (deviceId: string) => void;
  onUpgradeDirect: (deviceId: string) => void;
  onCopyIp: (device: DeviceNode) => void;
  onOpenAddModal: (groupId: string) => void;
}

function GroupIcon({ icon }: { icon: DeviceGroup['icon'] }) {
  switch (icon) {
    case 'home':
      return <Home size={13.5} strokeWidth={1.6} />;
    case 'work':
      return <Briefcase size={13.5} strokeWidth={1.6} />;
    case 'cloud':
      return <Cloud size={13.5} strokeWidth={1.6} />;
  }
}

export const DeviceGroupLane: React.FC<DeviceGroupLaneProps> = ({
  group,
  devices,
  collapsed,
  focused,
  networkMode,
  openInspectorId,
  onToggleCollapse,
  onToggleInspector,
  onOpenDesktop,
  onOpenTerminal,
  onOpenFileDrop,
  onOpenPortTunnel,
  onWakeDevice,
  onUpgradeDirect,
  onCopyIp,
  onOpenAddModal,
}) => {
  const onlineCount = devices.filter((d) => d.path !== 'offline').length;

  return (
    <section id={`group-${group.id}`} className={`group-lane ${focused ? 'focused' : ''}`}>
      <header className="group-header">
        <div className="group-header-left">
          <span className="group-icon">
            <GroupIcon icon={group.icon} />
          </span>
          <h2 className="group-title">{group.name}</h2>
          <span className="group-subtitle">{group.subtitle}</span>
        </div>

        <div className="group-header-right">
          <span className="group-count mono">
            {onlineCount} / {devices.length}
          </span>
          <button
            type="button"
            className="group-toggle"
            onClick={() => onToggleCollapse(group.id)}
            aria-label={collapsed ? '展开分组' : '折叠分组'}
          >
            {collapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
          </button>
        </div>
      </header>

      {!collapsed && (
        <div className="cards-grid">
          {devices.map((device) => (
            <DeviceCard
              key={device.id}
              device={device}
              networkMode={networkMode}
              inspectorOpen={openInspectorId === device.id}
              onToggleInspector={onToggleInspector}
              onOpenDesktop={onOpenDesktop}
              onOpenTerminal={onOpenTerminal}
              onOpenFileDrop={onOpenFileDrop}
              onOpenPortTunnel={onOpenPortTunnel}
              onWakeDevice={onWakeDevice}
              onUpgradeDirect={onUpgradeDirect}
              onCopyIp={onCopyIp}
            />
          ))}

          {/* Incipit-style quiet "+ Sheet" bar/card adapted as "+ 添加设备" */}
          <button
            type="button"
            className={`add-node-slot ${devices.length % 3 === 0 ? 'compact-bar' : ''}`}
            onClick={() => onOpenAddModal(group.id)}
          >
            <Plus size={14} strokeWidth={1.6} />
            <span>添加设备</span>
          </button>
        </div>
      )}
    </section>
  );
};
