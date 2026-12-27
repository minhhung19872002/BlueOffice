/**
 * Bullets and numbering of BlueSlide: the libraries under the two buttons and the dialog with
 * size, colour, first number, a character or a picture (`slide_edit::bullets`).
 */
import { useSymbolPickerLabels } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type { SlideBulletFormat, SlidePaintPalette } from '@blueoffice/platform';
import { Dialog, SymbolPicker } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import type { PaletteLoader } from './format/ShapeColorMenu';
import { ColorField, NumberField, drawn, plain, scheme } from './format/fields';
import dialog from './officeFeel.module.css';
import styles from './bullets.module.css';

interface Choice {
  id: string;
  sample: readonly [string, string, string];
  bullet: SlideBulletFormat;
}

/** Characters the bundled fonts have; the typeface is that of the text. */
export const BULLETS: readonly Choice[] = (
  [
    ['disc', '•'],
    ['ring', '○'],
    ['square', '▪'],
    ['hollowSquare', '□'],
    ['diamond', '◆'],
    ['arrow', '►'],
    ['check', '✓'],
  ] as const
).map(([id, c]) => ({ id, sample: [c, c, c], bullet: { kind: 'char', char: c, font: '' } }));

/** ST_TextAutonumberScheme. */
export const NUMBERS: readonly Choice[] = (
  [
    ['arabicPeriod', '1.', '2.', '3.'],
    ['arabicParenR', '1)', '2)', '3)'],
    ['romanUcPeriod', 'I.', 'II.', 'III.'],
    ['alphaUcPeriod', 'A.', 'B.', 'C.'],
    ['alphaLcParenR', 'a)', 'b)', 'c)'],
    ['alphaLcPeriod', 'a.', 'b.', 'c.'],
    ['romanLcPeriod', 'i.', 'ii.', 'iii.'],
  ] as const
).map(([scheme, a, b, c]) => ({
  id: scheme,
  sample: [a, b, c],
  bullet: { kind: 'number', scheme },
}));

const isOn = (c: Choice, now: SlideBulletFormat | undefined) =>
  c.bullet.kind === now?.kind &&
  (c.bullet.kind === 'number' ? c.bullet.scheme === now?.scheme : c.bullet.char === now?.char);

function Tiles({
  choices,
  now,
  onPick,
}: {
  choices: readonly Choice[];
  now: SlideBulletFormat | undefined;
  onPick: (b: SlideBulletFormat) => void;
}) {
  const { t } = useTranslation();
  const none = !now?.kind || now.kind === 'none';
  const tile = (id: string, label: string, on: boolean, b: SlideBulletFormat, face: ReactNode) => (
    <button
      key={id}
      type="button"
      className={styles.tile}
      data-bullet={id}
      aria-label={label}
      aria-pressed={on}
      title={label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => onPick(b)}
    >
      {face}
    </button>
  );
  return (
    <div className={styles.library}>
      {tile('none', t('slideBullets.none'), none, { kind: 'none' }, t('slideBullets.none'))}
      {choices.map((c) =>
        tile(
          c.id,
          t('listLibrary.item', { sample: c.sample.join(' ') }),
          isOn(c, now),
          c.bullet,
          c.sample.map((s, i) => (
            <span key={i} className={styles.line}>
              <span>{s}</span>
              <span className={styles.rule} />
            </span>
          )),
        ),
      )}
    </div>
  );
}

/** What is under the arrow of Bullets or Numbering. */
export function BulletMenu({
  kind,
  now,
  close,
  onPick,
  onMore,
}: {
  kind: 'bullet' | 'number';
  now: SlideBulletFormat | undefined;
  close: () => void;
  onPick: (b: SlideBulletFormat) => void;
  onMore: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div>
      <Tiles
        choices={kind === 'bullet' ? BULLETS : NUMBERS}
        now={now}
        onPick={(b) => {
          close();
          onPick(b);
        }}
      />
      <button
        type="button"
        className={styles.more}
        data-testid={`${kind}-more`}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          close();
          onMore();
        }}
      >
        {t('slideBullets.more')}
      </button>
    </div>
  );
}

export function BulletsDialog({
  tab: first,
  bullet,
  palette: load,
  pickPicture,
  onApply,
  onClose,
}: {
  tab: 'bullet' | 'number';
  bullet: SlideBulletFormat | undefined;
  palette: PaletteLoader;
  /** A picture file as base64. */
  pickPicture: () => Promise<string | null>;
  onApply: (b: SlideBulletFormat) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const labels = useSymbolPickerLabels();
  const [tab, setTab] = useState(first);
  const [now, setNow] = useState<SlideBulletFormat>(bullet ?? {});
  // Only what was changed is applied: paragraphs that differ keep the rest.
  const [change, setChange] = useState<SlideBulletFormat>({});
  const [symbols, setSymbols] = useState(false);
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
  const set = (b: SlideBulletFormat) => {
    setNow({ ...now, ...b });
    setChange({ ...change, ...b });
  };
  const color = now.textColor || !now.color ? scheme('tx1') : now.color;
  const tabs = ['bullet', 'number'] as const;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideBullets.title')}
      testId="slide-bullets"
      width={440}
      footer={
        <>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-bullets-reset"
            onClick={() => set({ size: 100, textColor: true, color: undefined, startAt: 1 })}
          >
            {t('slideStyles.reset')}
          </button>
          <button
            type="button"
            className={dialog.dialogButton}
            data-testid="slide-bullets-ok"
            onClick={() => onApply(change)}
          >
            {t('slideFeel.ok')}
          </button>
          <button type="button" className={dialog.dialogButton} onClick={onClose}>
            {t('slideFeel.cancel')}
          </button>
        </>
      }
    >
      <div
        role="tablist"
        aria-label={t('slideBullets.title')}
        className={styles.tabs}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
          const next = tab === 'bullet' ? 'number' : 'bullet';
          setTab(next);
          document.getElementById(`slide-bullets-${next}`)?.focus();
        }}
      >
        {tabs.map((x) => (
          <button
            key={x}
            id={`slide-bullets-${x}`}
            type="button"
            role="tab"
            aria-selected={tab === x}
            aria-controls="slide-bullets-page"
            tabIndex={tab === x ? 0 : -1}
            onClick={() => setTab(x)}
          >
            {t(x === 'bullet' ? 'slideEditor.bullets' : 'slideEditor.numbering')}
          </button>
        ))}
      </div>
      <div
        id="slide-bullets-page"
        role="tabpanel"
        aria-labelledby={`slide-bullets-${tab}`}
        className={styles.page}
      >
        <Tiles
          choices={tab === 'bullet' ? BULLETS : NUMBERS}
          now={now}
          onPick={(b) => set({ picture: undefined, ...b })}
        />
        <div className={styles.fields}>
          <NumberField
            id="slide-bullets-size"
            label={t('slideBullets.size')}
            value={Math.round(now.size ?? 100)}
            unit="%"
            min={25}
            max={400}
            onChange={(size) => set({ size })}
          />
          <ColorField
            id="slide-bullets-color"
            label={t('slideFormat.color')}
            value={drawn(color, palette)}
            palette={palette}
            onChange={(c) => set({ color: c, textColor: false })}
          />
          {tab === 'number' && (
            <NumberField
              id="slide-bullets-start"
              label={t('slideBullets.startAt')}
              value={now.startAt ?? 1}
              min={1}
              max={32767}
              onChange={(v) =>
                set({
                  startAt: Math.round(v),
                  ...(now.kind === 'number' ? {} : { kind: 'number', scheme: 'arabicPeriod' }),
                })
              }
            />
          )}
        </div>
        {tab === 'bullet' && (
          <div className={styles.buttons}>
            <button
              type="button"
              className={dialog.dialogButton}
              data-testid="slide-bullets-picture"
              onClick={() =>
                void pickPicture().then((picture) => {
                  if (picture) set({ kind: 'picture', picture });
                })
              }
            >
              {t('slideBullets.picture')}
            </button>
            <button
              type="button"
              className={dialog.dialogButton}
              data-testid="slide-bullets-custom"
              aria-expanded={symbols}
              onClick={() => setSymbols(!symbols)}
            >
              {t('slideBullets.customize')}
            </button>
            {now.kind === 'picture' && now.picture && (
              <img
                className={styles.picture}
                alt={t('slideBullets.pictureChosen')}
                src={`data:;base64,${now.picture}`}
              />
            )}
            {now.kind === 'char' && now.char && (
              <span
                className={styles.char}
                data-testid="slide-bullets-char"
                style={{ color: `#${drawn(color, palette).rgb || plain('000000').rgb}` }}
              >
                {now.char}
              </span>
            )}
          </div>
        )}
        {tab === 'bullet' && symbols && (
          <SymbolPicker
            labels={{ ...labels, insert: t('slideBullets.use') }}
            onInsert={(c, font) => {
              set({ kind: 'char', char: c, font: font ?? '', picture: undefined });
              setSymbols(false);
            }}
            onClose={() => setSymbols(false)}
          />
        )}
      </div>
    </Dialog>
  );
}
