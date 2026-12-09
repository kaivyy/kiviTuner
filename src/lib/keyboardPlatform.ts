export interface PlatformNavigatorDeps {
  platform?: string;
  userAgent?: string;
  userAgentDataPlatform?: string;
}

type NavigatorWithUAData = Navigator & {
  userAgentData?: {
    platform?: string;
  };
};

function resolvePlatformStrings(deps?: PlatformNavigatorDeps): {
  uaDataPlatform: string;
  platform: string;
  userAgent: string;
} {
  const hasExplicitOverride =
    deps !== undefined &&
    (deps.platform !== undefined ||
      deps.userAgent !== undefined ||
      deps.userAgentDataPlatform !== undefined);

  if (hasExplicitOverride) {
    return {
      uaDataPlatform: deps?.userAgentDataPlatform ?? '',
      platform: deps?.platform ?? '',
      userAgent: deps?.userAgent ?? '',
    };
  }

  if (typeof navigator === 'undefined') {
    return { uaDataPlatform: '', platform: '', userAgent: '' };
  }

  const nav = navigator as NavigatorWithUAData;
  return {
    uaDataPlatform: nav.userAgentData?.platform ?? '',
    platform: nav.platform ?? '',
    userAgent: nav.userAgent ?? '',
  };
}

const WINDOWS_PLATFORM_PATTERN = /\b(windows|win32|win64|winnt|wow64)\b/i;

export interface ModifierKeyState {
  ctrlKey: boolean;
  metaKey: boolean;
}

export interface ShortcutKeyEvent {
  key: string;
  code?: string;
  altKey?: boolean;
}

const MAC_MODIFIER_ORDER: Readonly<Record<string, number>> = {
  '⌃': 0,
  '⌥': 1,
  '⇧': 2,
  '⌘': 3,
};

const MAC_SYMBOL_SET = new Set(['⌃', '⌥', '⇧', '⌘']);

/** Returns `true` when running on Apple macOS (desktop WebView or browser). */
export function isMacOS(deps?: PlatformNavigatorDeps): boolean {
  const { uaDataPlatform, platform, userAgent } = resolvePlatformStrings(deps);
  return /Mac/i.test(`${uaDataPlatform} ${platform} ${userAgent}`);
}

/** Returns `true` when running on Microsoft Windows (desktop WebView2 or browser). */
export function isWindowsOS(deps?: PlatformNavigatorDeps): boolean {
  const { uaDataPlatform, platform, userAgent } = resolvePlatformStrings(deps);
  const combined = `${uaDataPlatform} ${platform} ${userAgent}`;
  if (/Mac/i.test(combined)) return false;
  return WINDOWS_PLATFORM_PATTERN.test(combined);
}

/**
 * Enforces the OS primary shortcut modifier exclusively:
 * `Cmd` (`metaKey && !ctrlKey`) on macOS; `Ctrl` (`ctrlKey && !metaKey`) elsewhere.
 */
export function isPrimaryModifierPressed(
  e: ModifierKeyState,
  mac = isMacOS()
): boolean {
  return mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
}

/**
 * Matches either logical `event.key` or physical `event.code` so macOS Option dead-keys
 * (e.g. `⌥⌘Z` producing `key === 'Ω'` with `code === 'KeyZ'`) resolve reliably.
 */
export function matchesShortcutKey(
  e: ShortcutKeyEvent,
  expectedKey: string,
  expectedCode?: string
): boolean {
  if (e.key.toLowerCase() === expectedKey.toLowerCase()) {
    return true;
  }
  return (
    expectedCode !== undefined &&
    e.code === expectedCode &&
    (Boolean(e.altKey) || e.key === 'Dead' || !/^[\x20-\x7e]$/.test(e.key))
  );
}

function mapSingleKeyForMac(token: string): string {
  switch (token) {
    case 'Ctrl':
      return '⌘';
    case 'Alt':
      return '⌥';
    case 'Shift':
      return '⇧';
    case 'Enter':
      return 'Return';
    case 'Delete':
    case 'Backspace':
      return '⌫';
    default:
      return token;
  }
}

/** Converts a canonical key sequence (`['Ctrl', 'Shift', 'S']`) into native OS keycaps. */
export function formatShortcutKeys(
  keys: readonly string[],
  mac = isMacOS(),
  shortcutId?: string
): string[] {
  if (!mac) return [...keys];
  if (shortcutId === 'nav-redo' || (keys.length === 2 && keys[0] === 'Ctrl' && keys[1].toUpperCase() === 'Y')) {
    return ['⇧', '⌘', 'Z'];
  }
  if (shortcutId === 'nav-shortcuts' || (keys.length === 1 && keys[0] === 'F1')) {
    return ['⌘', '/'];
  }

  const mapped = keys.map(mapSingleKeyForMac);
  const mods: string[] = [];
  const rest: string[] = [];
  for (const part of mapped) {
    if (part in MAC_MODIFIER_ORDER) {
      mods.push(part);
    } else {
      rest.push(part);
    }
  }
  mods.sort((a, b) => MAC_MODIFIER_ORDER[a] - MAC_MODIFIER_ORDER[b]);
  return [...mods, ...rest];
}

/**
 * Returns `false` on macOS when keycaps are modifier symbols + a single key/symbol
 * (rendered compactly like `⇧ ⌘ Z`), and `true` for pointer/multi-word chords (`⌥ + Drag`).
 */
export function shouldJoinShortcutWithPlus(
  displayKeys: readonly string[],
  mac = isMacOS()
): boolean {
  if (!mac) return true;
  if (displayKeys.length <= 1) return false;
  const tail = displayKeys[displayKeys.length - 1];
  const allLeadingAreSymbols = displayKeys.slice(0, -1).every((k) => MAC_SYMBOL_SET.has(k));
  if (!allLeadingAreSymbols) return true;
  return tail.length > 1 && !['Return', '⌫', 'Esc'].includes(tail);
}

/** Converts a canonical combo string (`'Ctrl+Shift+S'`, `'F1'`, `'Alt+Drag'`) for the active OS. */
export function formatShortcutCombo(combo: string, mac = isMacOS()): string {
  if (!mac) return combo;
  const trimmed = combo.trim();
  if (!trimmed) return combo;

  const rawParts = trimmed.split('+').map((p) => p.trim()).filter(Boolean);
  if (rawParts.length === 0) return combo;

  const displayKeys = formatShortcutKeys(rawParts, true);
  if (shouldJoinShortcutWithPlus(displayKeys, true)) {
    const tail = displayKeys[displayKeys.length - 1];
    const modPrefix = displayKeys.slice(0, -1).join('');
    return modPrefix ? `${modPrefix}+${tail}` : tail;
  }
  return displayKeys.join('');
}

const EMBEDDED_SHORTCUT_PATTERN =
  /Ctrl\+Shift\+[A-Za-z]|Ctrl\+Alt\+Z|Ctrl\+Y|Ctrl\+Scroll|Ctrl\+\\|Ctrl\+[A-Za-z/]|Alt\+Drag|Alt\+Click|Shift\+Drag|Shift\+Click|Shift\+Arrow Keys|Shift\+Arrows|Shift\+F|(?<![A-Za-z0-9_])F1(?![A-Za-z0-9_])/g;

/** Replaces Windows shortcut tokens inside prose/tooltips with macOS symbols when on macOS. */
export function formatShortcutText(text: string, mac = isMacOS()): string {
  if (!mac) return text;
  return text.replace(EMBEDDED_SHORTCUT_PATTERN, (match) => formatShortcutCombo(match, true));
}

function expandShortcutToken(raw: string): string[] {
  const trimmed = raw.trim();
  if (!trimmed) return [];
  if (trimmed === '+') return ['+'];
  const rawParts = trimmed.includes('+')
    ? trimmed.split('+').map((p) => p.trim()).filter(Boolean)
    : [trimmed];
  if (trimmed.endsWith('+')) {
    rawParts.push('+');
  }
  const tokens: string[] = [];
  for (const part of rawParts) {
    let rest = part;
    while (rest.length > 0 && MAC_SYMBOL_SET.has(rest[0])) {
      tokens.push(rest[0]);
      rest = rest.slice(1);
    }
    if (rest.length > 0) {
      tokens.push(rest);
    }
  }
  return tokens;
}

/** Returns searchable lowercase terms covering both canonical and OS-native key names. */
export function getShortcutSearchAliases(
  keys: readonly string[],
  mac = isMacOS(),
  shortcutId?: string
): string[] {
  const terms = new Set<string>();
  const addTokens = (list: readonly string[]) => {
    for (const k of list) {
      const low = k.toLowerCase();
      if (!low) continue;
      terms.add(low);
      if (low === 'ctrl') {
        terms.add('control');
        terms.add('cmd');
        terms.add('command');
        terms.add('⌘');
      } else if (low === '⌃') {
        terms.add('ctrl');
        terms.add('control');
      } else if (low === '⌘') {
        terms.add('cmd');
        terms.add('command');
      } else if (low === 'alt' || low === '⌥') {
        terms.add('alt');
        terms.add('option');
        terms.add('opt');
        terms.add('⌥');
      } else if (low === 'shift' || low === '⇧') {
        terms.add('shift');
        terms.add('⇧');
      } else if (low === 'enter' || low === 'return') {
        terms.add('enter');
        terms.add('return');
      } else if (low === 'delete' || low === 'backspace' || low === '⌫') {
        terms.add('delete');
        terms.add('backspace');
        terms.add('⌫');
      }
    }
  };
  for (const raw of keys) {
    const lowRaw = raw.trim().toLowerCase();
    if (lowRaw) terms.add(lowRaw);
  }
  const expanded = keys.flatMap(expandShortcutToken);
  addTokens(expanded);
  addTokens(formatShortcutKeys(expanded, mac, shortcutId));
  return Array.from(terms);
}
