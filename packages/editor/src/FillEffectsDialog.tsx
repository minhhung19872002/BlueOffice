/**
 * Design › Page Color › Fill Effects…: the page as a gradient, a texture, a pattern or a picture
 * (ECMA-376 Part 4, §19.1.2.5 fill of the page background).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, PatternFills } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogTabs,
} from '@blueoffice/ui';
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react';
import {
  gradientCss,
  gradientFill,
  gradientOf,
  patternFill,
  pictureFill,
  PRESET_GRADIENTS,
  rgbHex,
  SHADING_STYLES,
  textureFill,
  texturePng,
  TEXTURES,
  variantsOf,
  type GradientChoice,
} from './pageFill';
import { PatternSample } from './shapeFormat/panels';
import own from './FillEffectsDialog.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;
type Page = 'gradient' | 'texture' | 'pattern' | 'picture';
interface File {
  name: string;
  base64: string;
}

const PAGES = ['gradient', 'texture', 'pattern', 'picture'] as const;

/** Type of a picture by its first bytes, for a data address. */
const dataUrl = (base64: string) =>
  `data:image/${base64.startsWith('/9j') ? 'jpeg' : base64.startsWith('R0lG') ? 'gif' : 'png'};base64,${base64}`;
const picture = (base64: string, tiled: boolean, whole = false): CSSProperties => ({
  background: `url("${dataUrl(base64)}") center / ${tiled ? 'auto' : whole ? 'cover' : '100% 100%'} ${tiled ? 'repeat' : 'no-repeat'}`,
});

export function FillEffectsDialog({
  run,
  query,
  onClose,
  pickPicture,
}: {
  run: Run;
  query: Run;
  onClose: () => void;
  /** Choose a picture file. */
  pickPicture: () => Promise<File | null>;
}) {
  const { t } = useTranslation();
  const [page, setPage] = useState<Page>('gradient');
  const [g, setG] = useState<GradientChoice>({
    colors: 'two',
    color1: 'BDD7EE',
    color2: 'FFFFFF',
    light: 100,
    preset: 0,
    style: 'horizontal',
    variant: 0,
  });
  /** A texture of ours by name, or a file. */
  const [texture, setTexture] = useState<string | File | null>(null);
  const [patterns, setPatterns] = useState<PatternFills['patterns']>([]);
  const [pattern, setPattern] = useState('pct5');
  const [ink, setInk] = useState({ fg: '000000', bg: 'FFFFFF' });
  const [image, setImage] = useState<File | null>(null);
  const [lock, setLock] = useState(true);
  useEffect(() => {
    let live = true;
    void Promise.all([query({ cmd: 'patternFills' }), query({ cmd: 'design' })]).then(([p, d]) => {
      if (!live) return;
      setPatterns(p?.patternFills?.patterns ?? []);
      const design = d?.design;
      const fill = design?.pageFill;
      if (!fill) {
        const color1 = design?.pageColor;
        if (color1) setG((x) => ({ ...x, color1 }));
        return;
      }
      const first = design.pageColor ?? 'FFFFFF';
      const was = gradientOf(fill, first);
      if (was) setG(was);
      else if (fill.kind === 'pattern') {
        const c = fill.color2;
        setPage('pattern');
        setInk({ fg: first, bg: c ? rgbHex([c.r, c.g, c.b]) : 'FFFFFF' });
        if (fill.title) setPattern(fill.title);
      } else setPage(fill.kind === 'tile' ? 'texture' : 'picture');
      if (fill.kind === 'tile' && TEXTURES.includes(fill.title ?? '')) setTexture(fill.title!);
    });
    return () => {
      live = false;
    };
    // Read once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const set = (p: Partial<GradientChoice>) => setG((x) => ({ ...x, ...p }));
  const tile = patterns.find((p) => p.preset === pattern)?.tile;
  const command = (): EditCommand | null => {
    if (page === 'gradient') return gradientFill(g);
    if (page === 'texture')
      return typeof texture === 'string'
        ? textureFill(texture, texturePng(texture))
        : texture && textureFill(texture.name, texture.base64);
    if (page === 'pattern') return tile ? patternFill(pattern, tile, ink.fg, ink.bg) : null;
    return image && pictureFill(image.name, image.base64, lock);
  };
  const textureName = (name: string) => t(`fillEffects.textures.${name}`);
  const patternName = (preset: string) =>
    preset.startsWith('pct')
      ? `${preset.slice(3)}%`
      : t(`shapeFormatDoc.patterns.${preset}`, { defaultValue: preset });
  const colorField = (text: string, testId: string, value: string, on: (hex: string) => void) => (
    <DialogField text={text} width={84}>
      <input
        type="color"
        data-testid={testId}
        value={`#${value.toLowerCase()}`}
        onChange={(e) => on(e.target.value.slice(1).toUpperCase())}
      />
    </DialogField>
  );
  const sample = (): ReactNode => {
    if (page === 'gradient')
      return <span className={own.sample} style={{ background: gradientCss(g) }} />;
    if (page === 'texture') {
      const data = typeof texture === 'string' ? texturePng(texture) : texture?.base64;
      return <span className={own.sample} style={data ? picture(data, true) : undefined} />;
    }
    if (page === 'pattern')
      return (
        <span className={own.sample}>
          {tile && (
            <PatternSample
              tile={tile}
              fg={`#${ink.fg}`}
              bg={`#${ink.bg}`}
              width={104}
              height={64}
            />
          )}
        </span>
      );
    return (
      <span className={own.sample} style={image ? picture(image.base64, false, lock) : undefined} />
    );
  };
  const choice = (o: {
    key: string;
    label: string;
    on: boolean;
    pick: () => void;
    className: string;
    style?: CSSProperties;
    children?: ReactNode;
  }) => (
    <button
      key={o.key}
      type="button"
      className={`${own.choice} ${o.className}`}
      data-fill={o.key}
      aria-label={o.label}
      title={o.label}
      aria-pressed={o.on}
      style={o.style}
      onClick={o.pick}
    >
      {o.children}
    </button>
  );
  const cmd = command();
  return (
    <Dialog
      open
      dense
      width={440}
      title={t('fillEffects.title')}
      testId="fill-effects-dialog"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="fill-effects-ok"
          okDisabled={!cmd}
          onCancel={onClose}
          onOk={() => {
            if (!cmd) return;
            onClose();
            void run(cmd);
          }}
        />
      }
    >
      <DialogTabs
        label={t('fillEffects.title')}
        testId="fill-effects"
        value={page}
        onChange={setPage}
        tabs={PAGES.map((id) => ({ id, label: t(`fillEffects.pages.${id}`) }))}
      />
      <div role="tabpanel" className={own.page}>
        {page === 'gradient' && (
          <>
            <DialogGroup title={t('fillEffects.colors')} className={own.halves}>
              <div className={own.rows}>
                {(['one', 'two', 'preset'] as const).map((c) => (
                  <DialogField key={c} text={t(`fillEffects.${c}`)} reverse>
                    <input
                      type="radio"
                      name="fill-colors"
                      data-testid={`fill-colors-${c}`}
                      checked={g.colors === c}
                      onChange={() => set({ colors: c })}
                    />
                  </DialogField>
                ))}
              </div>
              <div className={own.rows}>
                {g.colors !== 'preset' &&
                  colorField(t('fillEffects.color1'), 'fill-color1', g.color1, (color1) =>
                    set({ color1 }),
                  )}
                {g.colors === 'two' &&
                  colorField(t('fillEffects.color2'), 'fill-color2', g.color2, (color2) =>
                    set({ color2 }),
                  )}
                {g.colors === 'one' && (
                  <DialogField text={t('fillEffects.darkLight')} width={84}>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      data-testid="fill-light"
                      value={g.light}
                      onChange={(e) => set({ light: Number(e.target.value) })}
                    />
                  </DialogField>
                )}
                {g.colors === 'preset' && (
                  <DialogField text={t('fillEffects.presetColors')} above>
                    <select
                      data-testid="fill-preset"
                      value={g.preset}
                      onChange={(e) => set({ preset: Number(e.target.value) })}
                    >
                      {PRESET_GRADIENTS.map(([name], i) => (
                        <option key={name} value={i}>
                          {t(`fillEffects.presets.${name}`)}
                        </option>
                      ))}
                    </select>
                  </DialogField>
                )}
              </div>
            </DialogGroup>
            <div className={own.halves}>
              <DialogGroup title={t('fillEffects.styles')} className={own.rows}>
                {SHADING_STYLES.map((s) => (
                  <DialogField key={s} text={t(`fillEffects.style.${s}`)} reverse>
                    <input
                      type="radio"
                      name="fill-style"
                      data-testid={`fill-style-${s}`}
                      checked={g.style === s}
                      onChange={() => set({ style: s, variant: 0 })}
                    />
                  </DialogField>
                ))}
              </DialogGroup>
              <DialogGroup title={t('fillEffects.variants')}>
                <div className={own.variants}>
                  {Array.from({ length: variantsOf(g.style) }, (_, variant) =>
                    choice({
                      key: `variant:${variant}`,
                      label: t('fillEffects.variant', { n: variant + 1 }),
                      on: g.variant === variant,
                      pick: () => set({ variant }),
                      className: own.variant!,
                      style: { background: gradientCss({ ...g, variant }) },
                    }),
                  )}
                </div>
              </DialogGroup>
            </div>
          </>
        )}
        {page === 'texture' && (
          <>
            <div className={own.textures} role="group" aria-label={t('fillEffects.pages.texture')}>
              {TEXTURES.map((name) =>
                choice({
                  key: `texture:${name}`,
                  label: textureName(name),
                  on: texture === name,
                  pick: () => setTexture(name),
                  className: own.texture!,
                  style: picture(texturePng(name), true),
                }),
              )}
            </div>
            <p className={own.name}>
              {typeof texture === 'string' ? textureName(texture) : texture?.name}
            </p>
            <DialogButton
              text={t('fillEffects.otherTexture')}
              testId="fill-other-texture"
              onClick={() => void pickPicture().then((f) => f && setTexture(f))}
            />
          </>
        )}
        {page === 'pattern' && (
          <>
            <div className={own.patterns} role="group" aria-label={t('fillEffects.pages.pattern')}>
              {patterns.map((p) =>
                choice({
                  key: `pattern:${p.preset}`,
                  label: patternName(p.preset),
                  on: p.preset === pattern,
                  pick: () => setPattern(p.preset),
                  className: own.pattern!,
                  children: <PatternSample tile={p.tile} fg={`#${ink.fg}`} bg={`#${ink.bg}`} />,
                }),
              )}
            </div>
            <p className={own.name}>{patternName(pattern)}</p>
            <div className={own.halves}>
              {colorField(t('fillEffects.foreground'), 'fill-fg', ink.fg, (fg) =>
                setInk({ ...ink, fg }),
              )}
              {colorField(t('fillEffects.background'), 'fill-bg', ink.bg, (bg) =>
                setInk({ ...ink, bg }),
              )}
            </div>
          </>
        )}
        {page === 'picture' && (
          <>
            <span
              className={own.picture}
              style={image ? picture(image.base64, false, lock) : undefined}
            />
            <p className={own.name}>{image?.name}</p>
            <DialogButton
              text={t('fillEffects.selectPicture')}
              testId="fill-select-picture"
              onClick={() => void pickPicture().then((f) => f && setImage(f))}
            />
            <DialogCheck
              text={t('fillEffects.lockAspect')}
              testId="fill-lock"
              checked={lock}
              onChange={setLock}
            />
          </>
        )}
      </div>
      <div className={own.sampleRow} aria-hidden="true">
        <span>{t('fillEffects.sample')}</span>
        {sample()}
      </div>
    </Dialog>
  );
}
