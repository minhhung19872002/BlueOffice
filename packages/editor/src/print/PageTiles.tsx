/** Orientation, paper and margins of the document on its Print page. */
import { useTranslation } from '@blueoffice/i18n';
import { lengthText, paperMeasures, PrintPicture, PrintTile } from './PrintTile';

/** A paper by name, in points. */
export interface PaperChoice {
  id: string;
  label: string;
  size: [number, number];
}

/** Margins by name: top, bottom, left, right in points. */
export interface MarginChoice {
  id: string;
  label: string;
  margins: [number, number, number, number];
}

export interface PageTilesProps {
  landscape: boolean;
  onLandscape: (landscape: boolean) => void;
  papers: readonly PaperChoice[];
  /** Id of the paper, or the name and size of one that is not listed. */
  paper: string | { label: string; size?: PaperChoice['size'] };
  onPaper: (id: string) => void;
  margins: readonly MarginChoice[];
  /** Id of the margins, or their widths when they are none of the choices. */
  margin: string | MarginChoice['margins'];
  onMargin: (id: string) => void;
  /** Opens the dialog with every measure. */
  onMore: () => void;
}

export function PageTiles(p: PageTilesProps) {
  const { t, i18n } = useTranslation();
  const widths = ([top, bottom, left, right]: MarginChoice['margins']) =>
    t('print.layout.marginsDetail', {
      top: lengthText(top, i18n.language),
      bottom: lengthText(bottom, i18n.language),
      left: lengthText(left, i18n.language),
      right: lengthText(right, i18n.language),
    });
  const face = (c: { label: string; size?: PaperChoice['size'] }) => ({
    label: c.label,
    detail: c.size && paperMeasures(c.size[0], c.size[1], i18n.language),
    icon: <PrintPicture of="paper" />,
  });
  return (
    <>
      <PrintTile
        id="orientation"
        label={t('pageSetup.orientation')}
        value={p.landscape ? 'landscape' : 'portrait'}
        choices={(['portrait', 'landscape'] as const).map((v) => ({
          value: v,
          label: t(`print.layout.orientation.${v}`),
          icon: <PrintPicture of={v} />,
        }))}
        onChange={(v) => p.onLandscape(v === 'landscape')}
      />
      <PrintTile
        id="paper-size"
        label={t('pageSetup.paper')}
        value={typeof p.paper === 'string' ? p.paper : ''}
        choices={p.papers.map((c) => ({ value: c.id, ...face(c) }))}
        other={typeof p.paper === 'string' ? undefined : face(p.paper)}
        onChange={p.onPaper}
        more={{ label: t('print.layout.morePapers'), onSelect: p.onMore }}
      />
      <PrintTile
        id="margins"
        label={t('pageSetup.margins')}
        value={typeof p.margin === 'string' ? p.margin : ''}
        choices={p.margins.map((m) => ({
          value: m.id,
          label: m.label,
          detail: widths(m.margins),
          icon: <PrintPicture of="margins" />,
        }))}
        other={
          typeof p.margin === 'string'
            ? undefined
            : {
                label: t('print.layout.otherMargins'),
                detail: widths(p.margin),
                icon: <PrintPicture of="margins" />,
              }
        }
        onChange={p.onMargin}
        more={{ label: t('print.layout.moreMargins'), onSelect: p.onMore }}
      />
    </>
  );
}
