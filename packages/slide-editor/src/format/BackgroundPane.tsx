/** Design › Format Background: the fill behind the objects of a slide. */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideBackgroundFormat,
  SlideCommand,
  SlideEditResult,
  SlidePaintFill,
  SlidePaintPalette,
} from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { Check, Section, paneKeys } from './fields';
import { FillFields, type PictureSources } from './FormatShapePane';
import styles from './format.module.css';

export function BackgroundPane({
  edit,
  slide,
  sources,
  master = false,
  run,
  hidden,
  onHide,
  onReset,
}: {
  /** Asked again whenever the engine answers an edit. */
  edit: SlideEditResult | null;
  /** The slide shown. */
  slide: number;
  sources: PictureSources;
  /** The master view, where a background takes no picture. */
  master?: boolean;
  run: (cmd: SlideCommand) => void;
  /** Graphics of the master and the layout are hidden. */
  hidden: boolean;
  onHide: () => void;
  onReset: () => void;
}) {
  const { t } = useTranslation();
  const { query } = sources;
  const [now, setNow] = useState<SlideBackgroundFormat | null>(null);
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'backgroundFormat' }).then(
      (r) => live && setNow(r?.backgroundFormat ?? null),
    );
    void query({ cmd: 'paintPalette' }).then((r) => live && setPalette(r?.paintPalette ?? null));
    return () => {
      live = false;
    };
  }, [query, edit, slide]);
  if (!now) return null;
  const set = (fill: SlidePaintFill, all?: boolean) =>
    run({ cmd: 'setBackgroundPaint', fill, ...(all ? { all } : {}) });
  return (
    <div className={styles.pane} data-testid="format-background" key={slide} onKeyDown={paneKeys}>
      <Section id="fill" title={t('slideFormat.fill')} open>
        <FillFields
          id="format-background-fill"
          t={t}
          fill={now.fill}
          palette={palette}
          set={set}
          sources={master ? undefined : sources}
          background
        />
        <Check
          id="format-background-hide"
          label={t('slideFormat.hideGraphics')}
          checked={hidden}
          onChange={onHide}
        />
      </Section>
      <div className={styles.actions}>
        <button
          type="button"
          data-testid="format-background-all"
          // A picture of the layout is not the slide's to give to the others.
          disabled={now.fill.kind === 'none' || (now.fill.kind === 'picture' && !now.own)}
          onClick={() => set(now.fill, true)}
        >
          {t('slideFormat.applyToAll')}
        </button>
        <button
          type="button"
          data-testid="format-background-reset"
          disabled={!now.own}
          onClick={onReset}
        >
          {t('slideFormat.resetBackground')}
        </button>
      </div>
    </div>
  );
}
