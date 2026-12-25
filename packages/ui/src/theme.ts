import { useCallback, useMemo, useSyncExternalStore } from 'react';

/** User choice: light, dark, high contrast, or follow the system (`auto`). */
export type ThemeSetting = 'light' | 'dark' | 'hc' | 'auto';
export type ResolvedTheme = 'light' | 'dark' | 'hc';

/** OS signals `auto` follows. */
export interface SystemThemeSignals {
  dark: boolean;
  /** `forced-colors: active` (Windows high contrast) or `prefers-contrast: more`. */
  highContrast: boolean;
}

/** Pure resolution of a setting against the OS signals (high contrast wins over dark). */
export function resolveTheme(setting: ThemeSetting, os: SystemThemeSignals): ResolvedTheme {
  if (setting !== 'auto') return setting;
  if (os.highContrast) return 'hc';
  return os.dark ? 'dark' : 'light';
}

function useMedia(query: string): boolean {
  const mql = useMemo(
    () => (typeof window !== 'undefined' && window.matchMedia ? window.matchMedia(query) : null),
    [query],
  );
  // Reads the state again once it listens: a change between the first render and the
  // subscription is not missed.
  return useSyncExternalStore(
    useCallback(
      (changed: () => void) => {
        mql?.addEventListener('change', changed);
        return () => mql?.removeEventListener('change', changed);
      },
      [mql],
    ),
    () => mql?.matches ?? false,
    () => false,
  );
}

/** Resolve `auto` with the OS preferences and keep it in sync. */
export function useResolvedTheme(setting: ThemeSetting): ResolvedTheme {
  const dark = useMedia('(prefers-color-scheme: dark)');
  const forced = useMedia('(forced-colors: active)');
  const more = useMedia('(prefers-contrast: more)');
  return resolveTheme(setting, { dark, highContrast: forced || more });
}

/** The next theme for the "Theme" toggle: light → dark → high contrast → light. */
export function nextTheme(current: ThemeSetting): ThemeSetting {
  return current === 'light' ? 'dark' : current === 'dark' ? 'hc' : 'light';
}
