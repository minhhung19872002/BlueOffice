/** Page settings of BlueDoc's Print page: they change the section with the cursor. */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, PageSetupSpec } from '@blueoffice/platform';
import { MARGINS, marginsOf, PAPER, paperOf } from '../DocDialogs';
import { PageTiles } from './PageTiles';

const pt = (twips: number) => twips / 20;
/** A name without the measures in it: those have a line of their own. */
const plain = (name: string) => name.replace(/\s*\([^()]*(in|cm|mm)\b[^()]*\)$/, '');

export function DocPrintLayout({
  setup,
  run,
  onTurn,
  onMore,
}: {
  setup: PageSetupSpec;
  run: (cmd: EditCommand) => unknown;
  /** Turns the page and its margins. */
  onTurn: () => void;
  onMore: () => void;
}) {
  const { t } = useTranslation();
  const landscape = setup.width > setup.height;
  const apply = (patch: Partial<PageSetupSpec>) =>
    void run({ cmd: 'setPageSetup', setup: { ...setup, ...patch }, scope: 'section' });
  const paper = paperOf(setup.width, setup.height);
  const margin = marginsOf(setup);
  const [short, long] = [Math.min(setup.width, setup.height), Math.max(setup.width, setup.height)];
  return (
    <PageTiles
      landscape={landscape}
      onLandscape={onTurn}
      papers={Object.entries(PAPER).map(([id, [w, h]]) => ({
        id,
        label: plain(t(`pageSetup.papers.${id}`)),
        size: [pt(w), pt(h)],
      }))}
      paper={
        paper === 'custom'
          ? { label: t('pageSetup.papers.custom'), size: [pt(short), pt(long)] }
          : paper
      }
      onPaper={(id) => {
        const size = PAPER[id];
        if (size)
          apply(
            landscape ? { width: size[1], height: size[0] } : { width: size[0], height: size[1] },
          );
      }}
      margins={Object.entries(MARGINS).map(([id, [top, bottom, left, right]]) => ({
        id,
        label: plain(t(`pageSetup.presets.${id}`)),
        margins: [pt(top), pt(bottom), pt(left), pt(right)],
      }))}
      margin={
        margin === 'custom'
          ? [
              pt(setup.marginTop),
              pt(setup.marginBottom),
              pt(setup.marginLeft),
              pt(setup.marginRight),
            ]
          : margin
      }
      onMargin={(id) => {
        const m = MARGINS[id];
        if (m) apply({ marginTop: m[0], marginBottom: m[1], marginLeft: m[2], marginRight: m[3] });
      }}
      onMore={onMore}
    />
  );
}
