import { useState, useEffect, useCallback } from 'react';

export type ThemeMode = 'light' | 'dark';

export const THEME_STORAGE_KEY = 'qlvb_theme_mode';
const THEME_CHANGED_EVENT = 'qlvb-theme-changed';
const LIGHT_THEME_COLOR = '#1e40af';
const DARK_THEME_COLOR = '#0f172a';

interface AndroidThemeBridge {
  setAppTheme?: (mode: string) => void;
  isSystemDarkMode?: () => boolean;
}

function getAndroidBridge(): AndroidThemeBridge | null {
  if (typeof window === 'undefined') return null;
  const bridge = (window as unknown as { AndroidBridge?: AndroidThemeBridge }).AndroidBridge;
  return bridge ?? null;
}

export function getStoredThemeChoice(): ThemeMode | null {
  if (typeof window === 'undefined') return null;
  try {
    const raw = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (raw === 'light' || raw === 'dark') return raw;
  } catch {
    // Ignore storage access errors
  }
  return null;
}

export function getSystemPrefersDark(): boolean {
  if (typeof window === 'undefined') return false;
  const bridge = getAndroidBridge();
  if (bridge && typeof bridge.isSystemDarkMode === 'function') {
    try {
      return Boolean(bridge.isSystemDarkMode());
    } catch {
      // Fallback to matchMedia
    }
  }
  if (typeof window.matchMedia !== 'function') return false;
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

export function getEffectiveTheme(): ThemeMode {
  const stored = getStoredThemeChoice();
  if (stored) return stored;
  return getSystemPrefersDark() ? 'dark' : 'light';
}

export function applyTheme(mode: ThemeMode, nativeValue?: string): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const isDark = mode === 'dark';
  const scheme = isDark ? 'only dark' : 'only light';

  root.classList.toggle('dark', isDark);
  root.style.colorScheme = scheme;
  root.style.backgroundColor = isDark ? '#020617' : '#ffffff';

  const metaScheme = document.querySelector('meta[name="color-scheme"]');
  if (metaScheme) {
    metaScheme.setAttribute('content', scheme);
  }

  const metaTheme = document.querySelector('meta[name="theme-color"]');
  if (metaTheme) {
    metaTheme.setAttribute('content', isDark ? DARK_THEME_COLOR : LIGHT_THEME_COLOR);
  }

  const bridge = getAndroidBridge();
  if (bridge && typeof bridge.setAppTheme === 'function') {
    try {
      bridge.setAppTheme(nativeValue ?? mode);
    } catch {
      // Ignore bridge errors
    }
  }
}

export function setThemeChoice(mode: ThemeMode): void {
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, mode);
    } catch {
      // Ignore storage access errors
    }
  }
  applyTheme(mode, mode);
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent<ThemeMode>(THEME_CHANGED_EVENT, { detail: mode }));
  }
}

let themeInitialized = false;

export function initTheme(): ThemeMode {
  const stored = getStoredThemeChoice();
  const current = stored ?? (getSystemPrefersDark() ? 'dark' : 'light');
  applyTheme(current, stored ?? `system:${current}`);

  if (!themeInitialized && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    themeInitialized = true;
    const mql = window.matchMedia('(prefers-color-scheme: dark)');
    const handleSystemChange = (e: MediaQueryListEvent) => {
      if (getStoredThemeChoice() !== null) return;
      const next: ThemeMode = e.matches ? 'dark' : 'light';
      applyTheme(next, `system:${next}`);
      window.dispatchEvent(new CustomEvent<ThemeMode>(THEME_CHANGED_EVENT, { detail: next }));
    };

    if (typeof mql.addEventListener === 'function') {
      mql.addEventListener('change', handleSystemChange);
    } else if (typeof mql.addListener === 'function') {
      mql.addListener(handleSystemChange);
    }
  }

  return current;
}

export function useAppTheme(): {
  theme: ThemeMode;
  isDark: boolean;
  setTheme: (mode: ThemeMode) => void;
} {
  const [theme, setThemeState] = useState<ThemeMode>(() => getEffectiveTheme());

  useEffect(() => {
    const sync = () => setThemeState(getEffectiveTheme());
    const onThemeChanged = (e: Event) => {
      const detail = (e as CustomEvent<ThemeMode>).detail;
      if (detail === 'light' || detail === 'dark') {
        setThemeState(detail);
      } else {
        sync();
      }
    };
    const onStorage = (e: StorageEvent) => {
      if (e.key === THEME_STORAGE_KEY) {
        const storedChoice = getStoredThemeChoice();
        const next = getEffectiveTheme();
        applyTheme(next, storedChoice ?? `system:${next}`);
        setThemeState(next);
      }
    };

    window.addEventListener(THEME_CHANGED_EVENT, onThemeChanged);
    window.addEventListener('storage', onStorage);

    let cleanupMedia: (() => void) | undefined;
    if (typeof window.matchMedia === 'function') {
      const mql = window.matchMedia('(prefers-color-scheme: dark)');
      const onMediaChange = (e: MediaQueryListEvent) => {
        if (getStoredThemeChoice() !== null) return;
        const next: ThemeMode = e.matches ? 'dark' : 'light';
        applyTheme(next, `system:${next}`);
        setThemeState(next);
      };
      if (typeof mql.addEventListener === 'function') {
        mql.addEventListener('change', onMediaChange);
        cleanupMedia = () => mql.removeEventListener('change', onMediaChange);
      } else if (typeof mql.addListener === 'function') {
        mql.addListener(onMediaChange);
        cleanupMedia = () => mql.removeListener(onMediaChange);
      }
    }

    return () => {
      window.removeEventListener(THEME_CHANGED_EVENT, onThemeChanged);
      window.removeEventListener('storage', onStorage);
      cleanupMedia?.();
    };
  }, []);

  const setTheme = useCallback((mode: ThemeMode) => {
    setThemeChoice(mode);
    setThemeState(mode);
  }, []);

  return {
    theme,
    isDark: theme === 'dark',
    setTheme,
  };
}
