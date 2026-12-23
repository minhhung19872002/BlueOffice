/** Shape Fill ▾ and Shape Outline ▾: the colours of the theme, or none. */
import type { SlidePaintColor, SlidePaintPalette } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { ColorPalette } from './fields';
import styles from './format.module.css';

export type PaletteLoader = () => Promise<SlidePaintPalette | null>;

export function ShapeColorMenu({
  load,
  none,
  onPick,
}: {
  load: PaletteLoader;
  /** Name of the choice without a colour. */
  none: string;
  onPick: (c: SlidePaintColor | null) => void;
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
      <ColorPalette palette={palette} value={null} onPick={onPick} />
      <button
        type="button"
        className={styles.none}
        data-color="none"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => onPick(null)}
      >
        {none}
      </button>
    </div>
  );
}
