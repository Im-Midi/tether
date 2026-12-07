import React, { useEffect, useRef } from 'react';
import { ArrowRight, Plus, Search } from 'lucide-react';

export type QuickFilter = 'all' | 'direct' | '#nas' | '#work' | '#cloud';

interface CommandDockProps {
  query: string;
  onQueryChange: (val: string) => void;
  activeFilter: QuickFilter;
  onFilterChange: (filter: QuickFilter) => void;
  totalDevices: number;
  onlineDevices: number;
  quotaLimit: number;
  onOpenAddModal: () => void;
  onConnectAssistCode: (code: string) => void;
}

const FILTER_ITEMS: { id: QuickFilter; label: string }[] = [
  { id: 'all', label: '全部' },
  { id: 'direct', label: 'P2P 直连' },
  { id: '#nas', label: '#nas' },
  { id: '#work', label: '#work' },
  { id: '#cloud', label: '#cloud' },
];

export const CommandDock: React.FC<CommandDockProps> = ({
  query,
  onQueryChange,
  activeFilter,
  onFilterChange,
  totalDevices,
  onlineDevices,
  quotaLimit,
  onOpenAddModal,
  onConnectAssistCode,
}) => {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        inputRef.current?.focus();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const normalizedDigits = query.replace(/\s+/g, '');
  const isAssistCode = /^\d{9}$/.test(normalizedDigits);

  return (
    <div className="dock-anchor">
      {isAssistCode && (
        <div className="assist-quick-banner">
          <span className="status-dot direct" />
          <span>
            检测到临时协助码 <strong className="mono">{normalizedDigits}</strong>（SPAKE2+ 端到端加密）
          </span>
          <button
            type="button"
            className="assist-connect-btn"
            onClick={() => onConnectAssistCode(normalizedDigits)}
          >
            立即远控 <ArrowRight size={11} style={{ display: 'inline', verticalAlign: -1 }} />
          </button>
        </div>
      )}

      <div className="command-dock" role="region" aria-label="悬浮指令与状态胶囊">
        <span className="wordmark">Tether.</span>

        <label className="dock-search-wrap">
          <Search size={13} strokeWidth={1.6} style={{ color: '#6b6f78', flexShrink: 0 }} />
          <input
            ref={inputRef}
            className="dock-search-input"
            type="text"
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder="搜索设备、IP 或 9 位协助码"
          />
          <span className="kbd-hint mono">⌘K</span>
        </label>

        <button
          type="button"
          className="dock-icon-btn"
          onClick={onOpenAddModal}
          title="登录即组网 / 添加新设备"
        >
          <Plus size={14} strokeWidth={1.8} />
        </button>

        <span className="dock-divider" />

        <div className="dock-metrics mono" title="个人 100 台设备以内永久免费 · 私钥不出本机">
          <span>
            {totalDevices}/{quotaLimit} 台免费
          </span>
          <span>·</span>
          <span style={{ color: '#9ab88a' }}>{onlineDevices} 在线</span>
        </div>

        <span className="dock-divider" />

        <div className="dock-filters">
          {FILTER_ITEMS.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`filter-pill ${activeFilter === item.id ? 'active' : ''}`}
              onClick={() => onFilterChange(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
