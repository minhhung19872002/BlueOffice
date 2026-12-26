/**
 * The web app is in English by default (like the desktop apps); the specs check the
 * Vietnamese interface, the language the person chose and the app remembers
 * (`blueoffice.language` in localStorage, apps/web/src/main.tsx).
 */
export function vietnamese(origin: string) {
  return {
    cookies: [],
    origins: [
      {
        origin,
        localStorage: [
          { name: 'blueoffice.language', value: 'vi-VN' },
          // The specs drive the full ribbon and the rulers (the desktop-like web look);
          // online-look.spec.ts checks the default online look.
          { name: 'blueoffice.webLayout', value: 'classic' },
          // Numbers follow the language, whatever region the test machine has
          // (region.spec.ts checks the browser's region).
          { name: 'blueoffice.region', value: 'interface' },
        ],
      },
    ],
  };
}
