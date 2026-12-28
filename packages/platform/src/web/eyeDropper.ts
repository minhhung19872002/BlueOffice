/** The EyeDropper API (WICG), in Chromium and WebView2; other browsers have none. */
interface EyeDropper {
  open(): Promise<{ sRGBHex: string }>;
}
type WithEyeDropper = { EyeDropper?: new () => EyeDropper };

/** Picks a colour of the screen; undefined where the browser cannot. */
export function screenColorPicker(): (() => Promise<string | null>) | undefined {
  const Dropper = (globalThis as WithEyeDropper).EyeDropper;
  if (!Dropper) return undefined;
  return async () => {
    try {
      const { sRGBHex } = await new Dropper().open();
      return sRGBHex.replace('#', '').toUpperCase();
    } catch (e) {
      // Esc.
      if (e instanceof DOMException && e.name === 'AbortError') return null;
      throw e;
    }
  };
}
