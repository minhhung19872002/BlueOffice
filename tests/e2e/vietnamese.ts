/**
 * The web app is in English by default (like the desktop apps); the specs check the
 * Vietnamese interface, the language the person chose and the app remembers
 * (`blueoffice.language` in localStorage, apps/web/src/main.tsx).
 */
export function vietnamese(origin: string) {
  return {
    cookies: [],
    origins: [{ origin, localStorage: [{ name: 'blueoffice.language', value: 'vi-VN' }] }],
  };
}
