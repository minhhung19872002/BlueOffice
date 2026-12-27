/** The Layout and New Slide menus: the layouts as small slides, their placeholders dashed. */
import type { SlideLayoutPreview } from '@blueoffice/platform';
import type { RibbonItem } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import { Flyout, type FlyoutEntry } from './flyout';
import type { RibbonContext } from './ribbonTabs';
import styles from './layoutGallery.module.css';

/** CSS pixels. */
const WIDTH = 150;

/** What a placeholder of any content takes, as six small marks; a picture's has one. */
function Marks({ kind }: { kind?: string }) {
  if (kind !== undefined && kind !== 'obj' && kind !== 'pic') return null;
  return (
    <span className={styles.marks} data-one={kind === 'pic' ? 'true' : undefined}>
      {Array.from({ length: kind === 'pic' ? 1 : 6 }, (_, i) => (
        <span key={i} />
      ))}
    </span>
  );
}

function Tile({
  item,
  look,
  draw,
  close,
}: {
  item: RibbonItem;
  look: SlideLayoutPreview | undefined;
  draw: RibbonContext['drawPage'];
  close: () => void;
}) {
  const ratio = look && look.page.width > 0 ? look.page.height / look.page.width : 9 / 16;
  return (
    <button
      type="button"
      className={styles.tile}
      data-command={item.id}
      aria-pressed={!!look?.used}
      disabled={item.enabled === false}
      title={item.label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        close();
        item.onSelect();
      }}
    >
      <span className={styles.page} style={{ width: WIDTH, height: Math.round(WIDTH * ratio) }}>
        {look && draw?.(look.page, WIDTH)}
        {look?.boxes.map(({ kind, rect: [x, y, w, h] }, i) => (
          <span
            key={i}
            className={styles.box}
            style={{
              left: `${x * 100}%`,
              top: `${y * 100}%`,
              width: `${w * 100}%`,
              height: `${h * 100}%`,
            }}
          >
            <Marks kind={kind} />
          </span>
        ))}
      </span>
      <span className={styles.name}>{item.label}</span>
    </button>
  );
}

export function LayoutGallery({
  c,
  items,
  close,
  pressed = false,
  more = [],
}: {
  c: RibbonContext;
  /** One command per layout, `<prefix>.<layout index>`; `menuHeading` starts a master. */
  items: readonly RibbonItem[];
  close: () => void;
  /** Mark the layout of the current slide. */
  pressed?: boolean;
  /** Commands under the layouts. */
  more?: readonly FlyoutEntry[];
}): ReactNode {
  const { query } = c;
  const [looks, setLooks] = useState<ReadonlyMap<number, SlideLayoutPreview>>(new Map());
  useEffect(() => {
    let live = true;
    void query?.({ cmd: 'layoutPreviews' }).then((r) => {
      if (live && r?.layoutPreviews)
        setLooks(
          new Map(r.layoutPreviews.map((l) => [l.index, pressed ? l : { ...l, used: false }])),
        );
    });
    return () => {
      live = false;
    };
  }, [query, pressed]);
  const masters: { name: string; items: RibbonItem[] }[] = [];
  for (const i of items) {
    if (i.menuHeading || !masters.length) masters.push({ name: i.menuHeading ?? '', items: [] });
    masters[masters.length - 1]?.items.push(i);
  }
  return (
    <div className={styles.gallery}>
      <div className={styles.scroll}>
        {masters.map((m, n) => (
          <div key={n} role="group" aria-label={m.name}>
            <div className={styles.heading} aria-hidden="true">
              {m.name}
            </div>
            <div className={styles.tiles}>
              {m.items.map((i) => (
                <Tile
                  key={i.id}
                  item={i}
                  look={looks.get(Number(i.id.split('.').pop()))}
                  draw={c.drawPage}
                  close={close}
                />
              ))}
            </div>
          </div>
        ))}
      </div>
      {more.length > 0 && <Flyout label={c.t('slideEditor.groupSlides')} entries={more} />}
    </div>
  );
}
