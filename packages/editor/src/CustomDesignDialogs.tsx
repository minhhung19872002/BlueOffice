import { useTranslation } from '@blueoffice/i18n';
import type { DesignState, EditCommand, EditResult, HeadLook } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import styles from './Editor.module.css';
import own from './CustomDesignDialogs.module.css';
import { freeName, loadThemeSets, saveColorSet, saveFontSet, saveStyleSet } from './themeSets';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

/** §20.1.6.2 clrScheme slots in schema order. */
const SLOTS = [
  'dk1',
  'lt1',
  'dk2',
  'lt2',
  'accent1',
  'accent2',
  'accent3',
  'accent4',
  'accent5',
  'accent6',
  'hlink',
  'folHlink',
] as const;

/** Slots that go by their `ST_ThemeColor` name in `DesignState.themeColors`. */
const PICKER: Partial<Record<(typeof SLOTS)[number], string>> = {
  dk1: 'text1',
  lt1: 'background1',
  dk2: 'text2',
  lt2: 'background2',
};

/** The colours the document has now, in the order of the slots. */
export function currentColors(design: DesignState): string[] {
  const now = new Map(design.themeColors ?? []);
  const base = design.themes.find((th) => th.id === design.theme) ?? design.themes[0];
  return SLOTS.map((slot, i) => now.get(PICKER[slot] ?? slot) ?? base?.colors[i] ?? '000000');
}

function Frame({
  title,
  testId,
  ok,
  disabled,
  onOk,
  onClose,
  extra,
  children,
}: {
  title: string;
  testId: string;
  ok: string;
  disabled?: boolean;
  onOk: () => void;
  onClose: () => void;
  extra?: ReactNode;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      width={440}
      testId={testId}
      footer={
        <>
          {extra}
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('dlg.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid={`${testId}-ok`}
            disabled={disabled}
            onClick={onOk}
          >
            {ok}
          </button>
        </>
      }
    >
      {children}
    </Dialog>
  );
}

/** The design of the document when the dialog opens. */
function useDesignOnce(run: Run, then: (d: DesignState) => void) {
  useEffect(() => {
    let live = true;
    void run({ cmd: 'design' }).then((r) => {
      if (live && r?.design) then(r.design);
    });
    return () => {
      live = false;
    };
    // Read once: what is typed in the dialog is not overwritten.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}

/** Design › Colors › Customize Colors: the twelve colours of the theme, kept under a name. */
export function CustomColorsDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [start, setStart] = useState<string[] | null>(null);
  const [colors, setColors] = useState<string[] | null>(null);
  const [name, setName] = useState(() =>
    freeName(
      loadThemeSets().colors.map((s) => s.name),
      (n) => t('design.custom.nextName', { n }),
    ),
  );
  useDesignOnce(run, (d) => {
    const now = currentColors(d);
    setStart(now);
    setColors(now);
  });
  return (
    <Frame
      title={t('design.custom.colorsTitle')}
      testId="custom-colors"
      ok={t('design.custom.save')}
      disabled={!colors || !name.trim()}
      onClose={onClose}
      onOk={() => {
        if (!colors) return;
        saveColorSet({ name: name.trim(), colors });
        onClose();
        void run({ cmd: 'applyThemeParts', colors, name: name.trim() });
      }}
      extra={
        <button
          type="button"
          className={styles.dialogButton}
          data-testid="custom-colors-reset"
          onClick={() => setColors(start)}
        >
          {t('design.custom.reset')}
        </button>
      }
    >
      <div className={own.colors}>
        {SLOTS.map((slot, i) => (
          <label key={slot} className={own.color}>
            <span>{t(`design.custom.slots.${slot}`)}</span>
            <input
              type="color"
              data-testid={`custom-color-${slot}`}
              disabled={!colors}
              value={`#${colors?.[i] ?? '000000'}`}
              onChange={(e) =>
                setColors(
                  (c) =>
                    c && c.map((v, k) => (k === i ? e.target.value.slice(1).toUpperCase() : v)),
                )
              }
            />
          </label>
        ))}
      </div>
      <NameField name={name} onChange={setName} testId="custom-colors-name" />
    </Frame>
  );
}

function NameField({
  name,
  onChange,
  testId,
}: {
  name: string;
  onChange: (v: string) => void;
  testId: string;
}) {
  const { t } = useTranslation();
  return (
    <label className={styles.field}>
      <span>{t('design.custom.name')}</span>
      <input
        data-testid={testId}
        maxLength={60}
        value={name}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}

/** Design › Fonts › Customize Fonts: the heading and body font of the theme under a name. */
export function CustomFontsDialog({
  run,
  fonts,
  onClose,
}: {
  run: Run;
  fonts: string[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [major, setMajor] = useState('');
  const [minor, setMinor] = useState('');
  const [name, setName] = useState(() =>
    freeName(
      loadThemeSets().fonts.map((s) => s.name),
      (n) => t('design.custom.nextName', { n }),
    ),
  );
  useDesignOnce(run, (d) => {
    setMajor(d.headingFont ?? '');
    setMinor(d.bodyFont ?? '');
  });
  const pick = (id: 'heading' | 'body', value: string, set: (v: string) => void) => (
    <label className={styles.field}>
      <span>{t(`design.custom.${id}`)}</span>
      <select
        data-testid={`custom-fonts-${id}`}
        value={value}
        onChange={(e) => set(e.target.value)}
      >
        {[...new Set([value, ...fonts])].map((f) => (
          <option key={f} value={f}>
            {f}
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <Frame
      title={t('design.custom.fontsTitle')}
      testId="custom-fonts"
      ok={t('design.custom.save')}
      disabled={!major || !minor || !name.trim()}
      onClose={onClose}
      onOk={() => {
        saveFontSet({ name: name.trim(), major, minor });
        onClose();
        void run({ cmd: 'applyThemeParts', major, minor, name: name.trim() });
      }}
    >
      {pick('heading', major, setMajor)}
      {pick('body', minor, setMinor)}
      <div className={own.sample} role="img" aria-label={t('design.custom.sample')}>
        <div style={{ fontFamily: `"${major}"`, fontSize: 20 }}>{t('design.sampleHeading')}</div>
        <div style={{ fontFamily: `"${minor}"` }}>{t('design.sampleBody')}</div>
      </div>
      <NameField name={name} onChange={setName} testId="custom-fonts-name" />
    </Frame>
  );
}

/** Design › Paragraph Spacing › Custom: the spacing of the paragraphs of the whole document. */
export function CustomSpacingDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [v, setV] = useState({ before: '0', after: '8', line: '1.15' });
  const num = (s: string) => Number(s.replace(',', '.'));
  const good =
    Object.values(v).every((s) => s.trim() !== '' && num(s) >= 0) &&
    num(v.before) <= 1584 &&
    num(v.after) <= 1584 &&
    num(v.line) >= 0.06 &&
    num(v.line) <= 132;
  const field = (id: 'before' | 'after' | 'line') => (
    <label className={styles.field}>
      <span>{t(`design.custom.${id}`)}</span>
      <input
        type="text"
        inputMode="decimal"
        data-testid={`custom-spacing-${id}`}
        value={v[id]}
        onChange={(e) => setV({ ...v, [id]: e.target.value })}
      />
    </label>
  );
  return (
    <Frame
      title={t('design.custom.spacingTitle')}
      testId="custom-spacing"
      ok={t('dlg.ok')}
      disabled={!good}
      onClose={onClose}
      onOk={() => {
        onClose();
        void run({
          cmd: 'setDefaultSpacing',
          before: Math.round(num(v.before) * 20),
          after: Math.round(num(v.after) * 20),
          line: Math.round(num(v.line) * 240),
        });
      }}
    >
      {field('before')}
      {field('after')}
      {field('line')}
    </Frame>
  );
}

/** Design › Style Set › Save as a New Style Set: Title and headings as they look now. */
export function SaveStyleSetDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const { t } = useTranslation();
  const [heads, setHeads] = useState<HeadLook[] | null>(null);
  const [name, setName] = useState(() =>
    freeName(
      loadThemeSets().styles.map((s) => s.name),
      (n) => t('design.custom.nextName', { n }),
    ),
  );
  useDesignOnce(run, (d) => setHeads(d.headLooks ?? null));
  return (
    <Frame
      title={t('design.custom.styleSetTitle')}
      testId="save-style-set"
      ok={t('design.custom.save')}
      disabled={!heads || !name.trim()}
      onClose={onClose}
      onOk={() => {
        if (heads) saveStyleSet({ name: name.trim(), heads });
        onClose();
      }}
    >
      <NameField name={name} onChange={setName} testId="save-style-set-name" />
      <p className={styles.hint}>{t('design.custom.styleSetHint')}</p>
    </Frame>
  );
}
