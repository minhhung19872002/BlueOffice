/** The shared colour picker in BlueDoc: the colours of the document's theme and command texts. */
import { useTranslation } from '@blueoffice/i18n';
import type { DesignState, FormatState } from '@blueoffice/platform';
import {
  HIGHLIGHT_COLORS,
  MoreColorsHost,
  THEME_SLOTS,
  ThemeColorPalette,
  colorName,
  parseWordColor,
  wordColor,
  type PickedColor,
  type ThemeColors,
  type Translate,
} from '@blueoffice/ui';
import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useState,
  type HTMLAttributes,
  type ReactNode,
} from 'react';

type LoadDesign = () => Promise<DesignState | null | undefined>;

/** Where the pickers of an editor find the theme of its document. */
class ThemeSource {
  /** The colours seen last: shown until the document has answered. */
  last: ThemeColors | null = null;
  load: LoadDesign = () => Promise.resolve(null);
  /** The editor says how the theme is asked for. */
  setLoad(load: LoadDesign) {
    this.load = load;
  }
}

const ThemeSourceContext = createContext<ThemeSource | null>(null);

/** Around an editor: its colour pickers offer the theme colours of its document. */
export function ThemeColorsScope({ children }: { children: ReactNode }) {
  const [source] = useState(() => new ThemeSource());
  return <ThemeSourceContext.Provider value={source}>{children}</ThemeSourceContext.Provider>;
}

/** The editor inside a scope says how to ask for the theme. */
export function useThemeSource(load: LoadDesign): void {
  const source = useContext(ThemeSourceContext);
  // Before the effects of the palettes: one shown together with the editor asks at once.
  useLayoutEffect(() => {
    source?.setLoad(load);
  }, [source, load]);
}

/** The colours by picker column of a `themeColors` state (§17.18.97 names, column order). */
export function themeOf(design: DesignState | null | undefined): ThemeColors | null {
  const list = design?.themeColors;
  if (list?.length !== THEME_SLOTS.length) return null;
  return Object.fromEntries(THEME_SLOTS.map((s, i) => [s, list[i]![1]])) as unknown as ThemeColors;
}

/** Colours of the document's theme, asked for when a picker opens. */
export function useThemeColors(): ThemeColors | null | undefined {
  const source = useContext(ThemeSourceContext);
  const [theme, setTheme] = useState(source?.last ?? null);
  useEffect(() => {
    if (!source) return;
    let live = true;
    void source.load().then((d) => {
      const now = themeOf(d);
      if (!now) return;
      source.last = now;
      if (live) setTheme(now);
    });
    return () => {
      live = false;
    };
  }, [source]);
  return source ? theme : undefined;
}

/** A colour of a state and its theme reference as one text (`RRGGBB@accent1+33`). */
export const withTheme = (hex: string | null | undefined, theme: string | null | undefined) =>
  hex && theme ? `${hex}@${theme}` : (hex ?? null);

/** The colour of the selected text, with its theme reference. */
export const textColorOf = (f: FormatState | null | undefined) =>
  withTheme(f?.color, f?.colorTheme);

/** `RRGGBB` of a colour text; for places that hold no theme colours and for drawing. */
export const plainColor = (text: string) => text.slice(0, 6);

/** CSS colour of a colour text; `none` = automatic or no colour. */
export const cssColor = (text: string | null | undefined, none = 'transparent') =>
  text ? `#${plainColor(text)}` : none;

/** What a colour text is called: the name of its theme colour, or its code. */
export function colorTextName(text: string, t: Translate): string {
  const c = parseWordColor(text);
  return c?.slot ? colorName(c, t) : `#${plainColor(text)}`;
}

export type ColorKind = 'color' | 'highlight' | 'shading';

/**
 * Colours of a menu or a box. Colours are texts as the commands take them: `RRGGBB`, with
 * `@accent1+33` for a theme colour; `null` = automatic (`color`) or no colour.
 */
export function ColorPalette({
  kind,
  value,
  onPick,
  testId,
  hover,
}: {
  kind: ColorKind;
  value: string | null | undefined;
  onPick: (color: string | null) => void;
  testId: string;
  /** Handlers of a swatch that previews its colour. */
  hover?: (color: string | null) => HTMLAttributes<HTMLButtonElement>;
}) {
  const { t } = useTranslation();
  const theme = useThemeColors();
  const text = (c: PickedColor | null) => c && wordColor(c);
  const shared = {
    t: t as Translate,
    value: value === undefined ? undefined : parseWordColor(value),
    testId: `${testId}-palette`,
    onPick: (c: PickedColor | null) => onPick(text(c)),
    hover: hover && ((c: PickedColor | null) => hover(text(c))),
  };
  if (kind === 'highlight')
    return (
      <ThemeColorPalette
        {...shared}
        none="noColor"
        standard={HIGHLIGHT_COLORS}
        columns={5}
        more={false}
      />
    );
  return (
    <ThemeColorPalette
      {...shared}
      theme={theme}
      none={kind === 'color' ? 'automatic' : 'noColor'}
    />
  );
}

/** The More Colors dialog of the editor's palettes. */
export function MoreColors() {
  const { t } = useTranslation();
  return <MoreColorsHost t={t as Translate} />;
}
