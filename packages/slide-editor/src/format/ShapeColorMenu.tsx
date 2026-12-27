/** Colour menus of the ribbon (fill, outline, text, highlight, background): the theme's, or none. */
import type { SlidePaintColor, SlidePaintPalette } from '@blueoffice/platform';
import { useEffect, useState, type ReactNode } from 'react';
import { ColorPalette } from './fields';
import styles from './format.module.css';

export type PaletteLoader = () => Promise<SlidePaintPalette | null>;

export function ShapeColorMenu({
  load,
  none,
  standard,
  onPick,
  onMore,
  more,
  children,
}: {
  load: PaletteLoader;
  /** Name of the choice without a colour. */
  none?: string;
  standard?: readonly string[];
  onPick: (c: SlidePaintColor | null) => void;
  onMore?: () => void;
  more?: boolean;
  /** More of the menu. */
  children?: ReactNode;
}) {
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => live && setPalette(p),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  return (
    <div>
      <ColorPalette
        palette={palette}
        value={null}
        standard={standard}
        onPick={onPick}
        onMore={onMore}
        more={more}
      />
      {none && (
        <button
          type="button"
          className={styles.none}
          data-color="none"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onPick(null)}
        >
          {none}
        </button>
      )}
      {children}
    </div>
  );
}
