// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type {
  ChartGallery,
  PictureCommand,
  SlideCommand,
  SlideEditResult,
} from '@blueoffice/platform';
import { Ribbon, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AltTextDialog } from '../src/altText';
import { slideGalleryLoader } from '../src/chartStyles';
import { chartTabs, pictureTab, transposed } from '../src/objectTabs';
import { chartColor, chartFillPatch, chartLinePatch, chartResets } from '../src/chartFormat';
import { chartSwitch } from '../src/chartSource';
import type { RibbonContext } from '../src/ribbonTabs';

afterEach(cleanup);

const i18n = createI18n('vi-VN');
const t = i18n.t.bind(i18n);
const svg = '<svg xmlns="http://www.w3.org/2000/svg"></svg>';
const gallery: ChartGallery = {
  styles: [{ id: 'paper', svg }],
  colors: [{ id: 'monoAccent1', colors: ['#123456'] }],
  layouts: [{ id: 'layout6', svg }],
  template: { name: '', kind: 'column' },
};

const context = (over: Partial<RibbonContext> = {}): RibbonContext => ({
  t: t as unknown as RibbonContext['t'],
  item: ((id: string, label: string, icon: ReactNode, size: RibbonItem['size'] = 'large') => ({
    id,
    label,
    icon,
    size,
    onSelect: () => undefined,
  })) as RibbonContext['item'],
  state: { hasDeck: true, hasText: false, hasSelection: true } as RibbonContext['state'],
  edit: null,
  run: vi.fn<(cmd: SlideCommand) => void>(),
  exec: vi.fn(),
  slides: [0],
  ...over,
});
const object = { language: 'en-US', size: { width: 72, height: 36 }, onResize: vi.fn() };
const groups = (tab: RibbonTab) => tab.groups.map((g) => g.id);
const show = (tab: RibbonTab) =>
  render(
    <I18nextProvider i18n={i18n}>
      <Ribbon tabs={[tab]} />
    </I18nextProvider>,
  );

const picture = (send: (c: PictureCommand) => void, artistic = async () => ['QUJD']) =>
  pictureTab(context(), {
    ...object,
    info: null,
    cropping: false,
    panels: { gallery: () => null, crop: () => null, recolor: () => undefined },
    send,
    artistic,
  });

const chart = (c: RibbonContext, load: () => Promise<ChartGallery | null>) =>
  chartTabs(c, {
    ...object,
    tr: t,
    load,
    element: 'chartArea',
    onElement: vi.fn(),
    paneOpen: false,
  });

describe('Picture Format', () => {
  it('has the groups of the reference, in its order', () => {
    expect(groups(picture(vi.fn()))).toEqual([
      'pictureAdjust',
      'pictureStyles',
      'pictureAccessibility',
      'pictureArrange',
      'pictureSize',
    ]);
  });

  it('a quick style on the ribbon and an artistic effect from its gallery', async () => {
    const send = vi.fn();
    show(picture(send));
    fireEvent.click(screen.getByTestId('picture.quickStyles-menu-strip-0'));
    expect(send).toHaveBeenLastCalledWith({ cmd: 'pictureQuickStyle', index: 0 });
    fireEvent.click(screen.getByTestId('picture.artistic-menu'));
    const blur = await waitFor(() => {
      const b = document.querySelector<HTMLElement>('[data-artistic="Blur"]');
      expect(b).toBeTruthy();
      return b!;
    });
    fireEvent.click(blur);
    expect(send).toHaveBeenLastCalledWith({ cmd: 'pictureArtistic', name: 'artisticBlur' });
  });
});

describe('Chart Design and Format', () => {
  it('has the groups of the reference, in its order', () => {
    const [design, format] = chart(context(), async () => gallery);
    expect(groups(design!)).toEqual(['chartLayouts', 'chartStyles', 'chartData', 'chartType']);
    expect(groups(format!)).toEqual([
      'chartSelection',
      'chartShapes',
      'chartShapeStyles',
      'chartTextStyles',
      'chartAccessibility',
      'chartArrange',
      'chartSize',
    ]);
  });

  it('loads the gallery through the slide command channel and applies with setChart', async () => {
    const sent: SlideCommand[] = [];
    const load = slideGalleryLoader(async (c) => {
      sent.push(c);
      return { chartGallery: gallery } as unknown as SlideEditResult;
    });
    const c = context();
    show(chart(c, load)[0]!);
    const paper = await screen.findByRole('button', { name: 'Giấy' });
    expect(sent[0]).toMatchObject({ cmd: 'chartGallery' });
    fireEvent.click(paper);
    expect(c.run).toHaveBeenLastCalledWith(
      expect.objectContaining({ cmd: 'setChart', style: 'paper' }),
    );
    fireEvent.click(screen.getByTestId('chart.colors-menu'));
    fireEvent.click(await screen.findByTestId('chart-colors-monoAccent1'));
    expect(c.run).toHaveBeenLastCalledWith(
      expect.objectContaining({
        cmd: 'setChart',
        colors: 'monoAccent1',
        texts: expect.objectContaining({ title: 'Tiêu đề biểu đồ' }) as unknown,
      }),
    );
  });

  it('Switch Row/Column turns categories into series and back', () => {
    const data = {
      categories: ['Q1', 'Q2', 'Q3'],
      series: [
        { name: 'North', values: [1, 2, 3] },
        { name: 'South', values: [4, null, 6] },
      ],
    };
    const turned = transposed(data);
    expect(turned).toEqual({
      categories: ['North', 'South'],
      series: [
        { name: 'Q1', values: [1, 4] },
        { name: 'Q2', values: [2, null] },
        { name: 'Q3', values: [3, 6] },
      ],
    });
    expect(transposed(turned)).toEqual(data);
  });
});

describe('Format tab of a chart', () => {
  const accent = { rgb: '4472C4', scheme: 'accent1', transparency: 0 };
  it('writes theme colours with their variants, other colours as they are', () => {
    expect(chartColor(accent)).toBe('accent1');
    expect(chartColor({ ...accent, lumMod: 40, lumOff: 60 })).toBe('accent1/40/60');
    expect(chartColor({ rgb: '112233', transparency: 0 })).toBe('#112233');
  });
  it('fills and outlines only what the element has', () => {
    expect(chartFillPatch('series.2', 'accent1')).toEqual({
      series: [{ index: 2, fill: 'accent1' }],
    });
    expect(chartFillPatch('gridlines', 'accent1')).toBeNull();
    expect(chartLinePatch('gridlines', null)).toEqual({ gridlines: { color: null } });
    expect(chartLinePatch('legend', null)).toBeNull();
    expect(chartResets('series.0')).toBe(true);
    expect(chartResets('title')).toBe(false);
  });
  it('names the Arrange commands; outline and shadow of the text, effects of the chart area', () => {
    const run = vi.fn<(cmd: SlideCommand) => void>();
    const elements = {
      chartArea: {
        fill: null,
        line: null,
        rounded: false,
        look: { dash: null, effects: [], bevel: null },
      },
      text: { color: null, line: null, shadow: false },
      shadow: false,
      series: [],
      groups: [],
      axes: null,
      has: {},
    };
    const edit = { chart: { elements } } as unknown as SlideEditResult;
    const format = chart(context({ run, edit }), async () => null)[1]!;
    const items = (id: string) => format.groups.find((g) => g.id === id)!.items;
    expect(items('chartArrange').every((i) => i.labelled)).toBe(true);
    expect(items('chartTextStyles').map((i) => i.id)).toEqual([
      'chart.textStyles',
      'chart.textFill',
      'chart.textOutline',
      'chart.textEffects',
    ]);
    const effects = items('chartShapeStyles').find((i) => i.id === 'chart.shapeEffects')!;
    expect(effects.enabled).toBe(true);
    const { container } = render(<>{effects.menuContent!(() => undefined)}</>);
    const kinds = [...container.querySelectorAll('[data-flyout]')];
    expect(kinds.map((x) => x.getAttribute('data-flyout'))).toEqual([
      'shadow',
      'glow',
      'softEdges',
      'bevel',
    ]);
    items('chartTextStyles')[3]!.menu![1]!.onSelect();
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setChart', elements: { text: { shadow: true } } });
  });
  it('Insert Shapes shows three rows of shapes; a chart cannot change its shape', () => {
    const tab = chart(context(), async () => null)[1]!;
    const group = { ...tab, groups: tab.groups.filter((g) => g.id === 'chartShapes') };
    const { container } = show(group);
    const tiles = [...container.querySelectorAll('[data-command^="insert."]')];
    expect(tiles.map((x) => x.getAttribute('data-command')).slice(0, 4)).toEqual([
      'insert.textBox',
      'insert.rect',
      'insert.shape.roundRect',
      'insert.ellipse',
    ]);
    expect(tiles).toHaveLength(9);
    expect(group.groups[0]!.items[1]).toMatchObject({ id: 'shape.changeMenu', enabled: false });
  });
  it('Switch Row/Column turns the range, or the data of a chart without one', async () => {
    const run = vi.fn(async (_c: SlideCommand) => null);
    const query = vi.fn(async (_c: SlideCommand) => answer);
    let answer = { chartSource: { range: 'Sheet1!$A$1:$C$4', byRow: false } } as SlideEditResult;
    const turned = { categories: [], series: [] };
    await chartSwitch({ run, query }, () => turned);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setChartSource',
      range: 'Sheet1!$A$1:$C$4',
      byRow: true,
    });
    answer = { chartSource: { range: null, byRow: false } } as SlideEditResult;
    await chartSwitch({ run, query }, () => turned);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setChart', data: turned });
  });
});

describe('Alt Text', () => {
  it('saves the description; a decorative object has none', () => {
    const onSave = vi.fn();
    const dialog = () =>
      render(
        <I18nextProvider i18n={i18n}>
          <AltTextDialog
            shape={{ id: 7, descr: 'Old', decorative: false }}
            onClose={vi.fn()}
            onSave={onSave}
          />
        </I18nextProvider>,
      );
    dialog();
    expect(screen.getByTestId<HTMLTextAreaElement>('alt-text').value).toBe('Old');
    fireEvent.change(screen.getByTestId('alt-text'), { target: { value: 'A lake' } });
    fireEvent.click(screen.getByTestId('alt-text-save'));
    expect(onSave).toHaveBeenLastCalledWith({ id: 7, descr: 'A lake', decorative: false });
    cleanup();
    dialog();
    fireEvent.click(screen.getByTestId('alt-text-decorative'));
    fireEvent.click(screen.getByTestId('alt-text-save'));
    expect(onSave).toHaveBeenLastCalledWith({ id: 7, descr: '', decorative: true });
  });
});
