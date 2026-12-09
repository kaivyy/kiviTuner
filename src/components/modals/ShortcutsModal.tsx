import React, { useState, useEffect, useMemo, useRef } from 'react';
import { Keyboard, Search, Sliders, Box, Activity, Binary, Command, Gauge, X } from 'lucide-react';
import { FloatingWindow } from '../layout/FloatingWindow';
import { TOOL_WINDOW_SPECS } from '../layout/toolWindowRegistry';
import {
  formatShortcutKeys,
  formatShortcutText,
  getShortcutSearchAliases,
  isMacOS,
  shouldJoinShortcutWithPlus,
} from '../../lib/keyboardPlatform.ts';
import {
  SHORTCUTS_REGISTRY,
  type ShortcutItem,
  type CategoryFilter,
} from './shortcutsData.ts';

export * from './shortcutsData.ts';

export interface ShortcutsModalProps {
  isOpen: boolean;
  onClose: () => void;
  standalone?: boolean;
}

export const ShortcutsModal: React.FC<ShortcutsModalProps> = ({
  isOpen,
  onClose,
  standalone = false,
}) => {
  const [searchQuery, setSearchQuery] = useState('');
  const [activeCategory, setActiveCategory] = useState<CategoryFilter>('All');
  const searchInputRef = useRef<HTMLInputElement>(null);
  const mac = isMacOS();

  // Focus search input when modal opens
  useEffect(() => {
    if (isOpen) {
      setSearchQuery('');
      setActiveCategory('All');
      const timer = setTimeout(() => {
        searchInputRef.current?.focus();
      }, 50);
      return () => clearTimeout(timer);
    }
  }, [isOpen]);

  // Filter shortcuts
  const filteredShortcuts = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return SHORTCUTS_REGISTRY.filter((item) => {
      const matchesCategory =
        activeCategory === 'All' || item.category === activeCategory;
      if (!matchesCategory) return false;

      if (!q) return true;

      const keysMatch = getShortcutSearchAliases(item.keys, mac, item.id).some((k) =>
        k.includes(q)
      );
      const actionMatch = item.action.toLowerCase().includes(q);
      const descMatch = item.description.toLowerCase().includes(q);
      const catMatch = item.category.toLowerCase().includes(q);

      return keysMatch || actionMatch || descMatch || catMatch;
    });
  }, [searchQuery, activeCategory, mac]);

  // Group by category when 'All' is selected
  const categoriesList: Array<{
    name:
      | 'Navigation & Workspace'
      | '2D Heatmap Matrix'
      | '3D Surface View'
      | '2D Waveform'
      | 'Hex Viewer'
      | 'Acquisition';
    icon: React.ReactNode;
  }> = [
    {
      name: 'Navigation & Workspace',
      icon: <Command className="h-4 w-4 text-kiviAccent" />,
    },
    {
      name: '2D Heatmap Matrix',
      icon: <Sliders className="h-4 w-4 text-kiviGreen" />,
    },
    {
      name: '3D Surface View',
      icon: <Box className="h-4 w-4 text-kiviWarn" />,
    },
    {
      name: '2D Waveform',
      icon: <Activity className="h-4 w-4 text-kiviAccent" />,
    },
    {
      name: 'Hex Viewer',
      icon: <Binary className="h-4 w-4 text-kiviGreen" />,
    },
    {
      name: 'Acquisition',
      icon: <Gauge className="h-4 w-4 text-kiviRed" />,
    },
  ];

  const spec = TOOL_WINDOW_SPECS.shortcuts;

  return (
    <FloatingWindow
      windowId="shortcuts"
      isOpen={isOpen}
      onClose={onClose}
      title="Keyboard Shortcuts Cheatsheet"
      titleId="shortcuts-modal-title"
      badge="Keyboard Reference"
      icon={<Keyboard className="h-4 w-4" />}
      defaultWidth={spec.width}
      defaultHeight={spec.height}
      minWidth={spec.minWidth}
      minHeight={spec.minHeight}
      dock={spec.dock}
      standalone={standalone}
      popoutToolId="shortcuts"
      closeLabel="Close shortcuts dialog"
      footer={
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-6 py-2.5 text-xs text-kiviMuted">
          <div className="flex items-center gap-2">
            <span className="inline-flex items-center justify-center rounded border border-kiviBorder/70 bg-kiviElevated px-1.5 py-0.5 font-sans text-[10px] text-kiviSecondary">
              Esc
            </span>
            <span>Closes active window</span>
          </div>
          <div className="text-[11px] text-kiviMuted">
            kiviTuner Calibration Suite &bull; Keyboard Reference
          </div>
        </div>
      }
    >
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        {/* Search Bar & Category Filters */}
        <div className="shrink-0 border-b border-kiviBorder bg-kiviSurface px-6 py-3 space-y-3">
          <div className="relative">
            <Search className="absolute left-3 top-2.5 h-4 w-4 text-kiviMuted" />
            <input
              ref={searchInputRef}
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={
                mac
                  ? 'Search shortcuts by key or action (e.g. Cmd, Smooth, Interpolate, Zoom)...'
                  : 'Search shortcuts by key or action (e.g. Ctrl, Smooth, Interpolate, Zoom)...'
              }
              className="w-full rounded-md border border-kiviBorder/70 bg-kiviBg py-2 pl-9 pr-8 text-xs text-kiviInk placeholder:text-kiviMuted focus:border-kiviAccent/40 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent focus:ring-1 focus:ring-kiviAccent transition-colors"
            />
            {searchQuery && (
              <button
                type="button"
                aria-label="Clear shortcut search"
                onClick={() => setSearchQuery('')}
                className="cursor-pointer absolute right-2.5 top-2.5 text-kiviMuted hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </div>

          {/* Category Tabs */}
          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <button
              type="button"
              onClick={() => setActiveCategory('All')}
              className={`rounded-md px-3 py-1 font-medium transition-colors ${
                activeCategory === 'All'
                  ? 'bg-kiviAccent/15 text-kiviAccent border border-kiviAccent/40'
                  : 'bg-kiviElevated text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk'
              }`}
            >
              All ({SHORTCUTS_REGISTRY.length})
            </button>
            {categoriesList.map((cat) => {
              const count = SHORTCUTS_REGISTRY.filter((s) => s.category === cat.name).length;
              const isSelected = activeCategory === cat.name;
              return (
                <button
                  key={cat.name}
                  type="button"
                  onClick={() => setActiveCategory(cat.name)}
                  className={`flex items-center gap-1.5 rounded-md px-2.5 py-1 font-medium transition-colors ${
                    isSelected
                      ? 'bg-kiviAccent/15 text-kiviAccent border border-kiviAccent/40'
                      : 'bg-kiviElevated text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk'
                  }`}
                >
                  {cat.icon}
                  <span>{cat.name}</span>
                  <span className="text-[10px] text-kiviMuted">({count})</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Shortcuts List Content */}
        <div className="flex-1 overflow-y-auto p-6 space-y-6">
          {filteredShortcuts.length === 0 ? (
            <div className="flex flex-col items-center justify-center py-12 text-center text-kiviMuted">
              <Keyboard className="h-8 w-8 text-kiviMuted mb-2" />
              <p className="text-sm font-medium text-kiviMuted">No shortcuts matched your search</p>
              <p className="text-xs text-kiviMuted mt-1">
                {mac
                  ? 'Try searching for keys like "Cmd", "Shift", or terms like "Interpolate"'
                  : 'Try searching for keys like "Ctrl", "Shift", or terms like "Interpolate"'}
              </p>
            </div>
          ) : activeCategory === 'All' && !searchQuery ? (
            // Render sectioned view by category when browsing all without search
            categoriesList.map((cat) => {
              const items = filteredShortcuts.filter((s) => s.category === cat.name);
              if (items.length === 0) return null;
              return (
                <div key={cat.name} className="space-y-2.5">
                  <div className="flex items-center gap-2 border-b border-kiviBorder pb-1.5">
                    {cat.icon}
                    <h3 className="text-xs font-semibold uppercase tracking-wider text-kiviSecondary">
                      {cat.name}
                    </h3>
                  </div>
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                    {items.map((shortcut) => (
                      <ShortcutCard key={shortcut.id} item={shortcut} mac={mac} />
                    ))}
                  </div>
                </div>
              );
            })
          ) : (
            // Render flat grid when filtered
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
              {filteredShortcuts.map((shortcut) => (
                <ShortcutCard key={shortcut.id} item={shortcut} mac={mac} />
              ))}
            </div>
          )}
        </div>
      </div>
    </FloatingWindow>
  );
};

interface ShortcutCardProps {
  item: ShortcutItem;
  mac: boolean;
}

const ShortcutCard: React.FC<ShortcutCardProps> = ({ item, mac }) => {
  const displayKeys = formatShortcutKeys(item.keys, mac, item.id);
  const joinWithPlus = shouldJoinShortcutWithPlus(displayKeys, mac);
  const displayDescription = mac
    ? item.id === 'nav-redo'
      ? 'Reapply undone calibration changes (⌘Y also supported)'
      : item.id === 'nav-shortcuts'
        ? 'Open this keyboard shortcuts quick reference modal (F1 also supported)'
        : formatShortcutText(item.description, true)
    : item.description;

  return (
    <div className="flex items-center justify-between rounded-lg border border-kiviBorder bg-kiviBg p-2.5 hover:border-kiviBorder/70 hover:bg-kiviBg transition-colors">
      <div className="flex flex-col pr-3">
        <span className="text-xs font-medium text-kiviInk">{item.action}</span>
        <span className="text-[11px] text-kiviMuted leading-tight">{displayDescription}</span>
      </div>

      <div className="flex items-center gap-1 shrink-0">
        {displayKeys.map((key, idx) => (
          <React.Fragment key={idx}>
            <kbd className="inline-block rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-0.5 font-sans text-[11px] font-semibold text-kiviAccent">
              {key}
            </kbd>
            {joinWithPlus && idx < displayKeys.length - 1 && (
              <span className="text-[10px] text-kiviMuted">+</span>
            )}
          </React.Fragment>
        ))}
      </div>
    </div>
  );
};
