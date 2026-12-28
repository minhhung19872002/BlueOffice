// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import { setTextScale, type EngineHost, type FormatMark } from '@blueoffice/platform';
import { clipAround, DocumentView } from '../src/DocumentView';
import { drawFormattingMarks, markSymbol, type MarkCanvas } from '../src/marks';

const mark = (kind: FormatMark['kind'], x: number, w = 4): FormatMark => ({
  kind,
  x,
  w,
  top: 70,
  h: 16,
  baseline: 82,
  size: 12,
});

function fakeCanvas() {
  const calls: string[] = [];
  const ctx: MarkCanvas = {
    save: () => calls.push('save'),
    restore: () => calls.push('restore'),
    setTransform: (a) => calls.push(`scale ${a}`),
    beginPath: () => {},
    moveTo: () => {},
    lineTo: () => {},
    stroke: () => calls.push('stroke'),
    fillRect: () => calls.push('dot'),
    fillText: (t, x) => calls.push(`text ${t} ${x.toFixed(1)}`),
    setLineDash: () => {},
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
  };
  return { ctx, calls };
}

describe('the faded text of the document', () => {
  it('leaves the objects of the header out', () => {
    expect(clipAround(100, 200, [])).toBe('');
    expect(clipAround(100, 200, [{ x: 10, y: 20, w: 30, h: 40 }])).toBe(
      'path(evenodd, "M0 0h100v200h-100zM10 20h30v40h-30z")',
    );
  });
});

describe('formatting marks', () => {
  it('draws ¶ at paragraph ends, dots for spaces, arrows for tabs', () => {
    const { ctx, calls } = fakeCanvas();
    drawFormattingMarks(
      ctx,
      [mark('space', 80), mark('tab', 90, 30), mark('lineBreak', 130), mark('paragraph', 140, 0)],
      2,
    );
    expect(calls[1]).toBe('scale 2');
    expect(calls).toContain('dot');
    expect(calls.some((c) => c.startsWith('text →'))).toBe(true);
    expect(calls.some((c) => c.startsWith('text ↵'))).toBe(true);
    expect(calls).toContain('text ¶ 140.5');
    expect(calls.at(-1)).toBe('restore');
  });

  it('draws page breaks as a rule and has a symbol for each visible kind', () => {
    const { ctx, calls } = fakeCanvas();
    drawFormattingMarks(ctx, [mark('pageBreak', 72, 0)], 1);
    expect(calls).toContain('stroke');
    expect(markSymbol('paragraph')).toBe('¶');
    expect(markSymbol('tab')).toBe('→');
    expect(markSymbol('pageBreak')).toBe('');
    // Table cells and rows end with ¤.
    expect(markSymbol('cellEnd')).toBe('¤');
    expect(markSymbol('rowEnd')).toBe('¤');
  });
});

describe('DocumentView page modes', () => {
  afterEach(() => setTextScale(1));

  const info = {
    name: 'a.docx',
    kind: 'doc',
    pageCount: 2,
    pages: [
      { width: 595, height: 842 },
      { width: 595, height: 842 },
    ],
    wordCount: 0,
  } as Parameters<DocumentView['setDocument']>[0];

  it('keeps pages at their size on screen whatever the text size of the system', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const v = new DocumentView(host, {} as EngineHost);
    v.setDocument(info);
    const width = () => parseFloat(host.querySelector<HTMLElement>('.bo-page')!.style.width);
    const plain = width();
    expect(plain).toBeCloseTo((595 * 96) / 72, 3);
    for (const scale of [1.1, 1.5]) {
      setTextScale(scale);
      // A CSS pixel is `scale` times larger now.
      expect(width() * scale).toBeCloseTo(plain, 3);
      expect(v.pxPerPoint * scale).toBeCloseTo(96 / 72, 6);
      expect(v.zoom).toBe(1);
    }
    v.setZoom(2);
    expect(v.zoom).toBe(2);
    expect(width() * 1.5).toBeCloseTo(2 * plain, 3);
    v.dispose();
    setTextScale(1.1);
    expect(host.querySelector('.bo-page')).toBeNull();
  });

  it('shades text only, and keeps the number of pages in a row that was asked for', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const v = new DocumentView(host, {} as EngineHost);
    v.setDocument(info);
    const rect = { page: 0, x: 80, y: 60, w: 100, h: 60 };
    v.setSelection(null, [rect]);
    expect(host.querySelectorAll('.bo-sel').length).toBe(1);
    v.setObjectHandles(rect);
    expect(host.querySelectorAll('.bo-sel').length).toBe(0);
    const content = host.querySelector<HTMLElement>('.bo-doc-scroller > div')!;
    v.showPagesAcross(4, 2, true);
    const page = parseFloat(host.querySelector<HTMLElement>('.bo-page')!.style.width);
    expect(parseFloat(content.style.maxWidth)).toBeGreaterThanOrEqual(4 * page + 3 * 16);
    expect(parseFloat(content.style.maxWidth)).toBeLessThan(5 * page);
    v.showPagesAcross(2);
    expect(content.style.maxWidth).toBe('');
    v.dispose();
  });

  it('stays at a selected object that is in view though its anchor is above', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const v = new DocumentView(host, {} as EngineHost);
    v.setDocument(info);
    const scroller = host.querySelector<HTMLElement>('.bo-doc-scroller')!;
    Object.defineProperty(scroller, 'clientHeight', { value: 400 });
    const caret = { page: 0, x: 80, y: 60, h: 15 };
    scroller.scrollTop = 500;
    v.setObjectHandles({ page: 0, x: 80, y: 450, w: 100, h: 60 });
    v.setSelection(caret, []);
    expect(scroller.scrollTop).toBe(500);
    // Without one the caret is shown.
    v.setObjectHandles(null);
    v.setSelection(caret, []);
    expect(scroller.scrollTop).toBe(0);
    v.dispose();
  });

  it('stacks pages without gaps in web and draft views, dashed page boundaries in draft', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const v = new DocumentView(host, {} as EngineHost);
    v.setDocument(info);
    const pages = () => [...host.querySelectorAll<HTMLElement>('.bo-page')];
    expect(pages()[0]?.style.boxShadow).not.toBe('none');
    v.setPageMode('draft');
    expect(v.pageMode).toBe('draft');
    expect(pages()[0]?.style.boxShadow).toBe('none');
    expect(pages()[1]?.style.borderTop).toContain('dashed');
    v.setPageMode('web');
    expect(pages()[1]?.style.borderTop).toBe('');
    const content = host.querySelector<HTMLElement>('.bo-doc-scroller > div');
    expect(content?.style.gap).toBe('0px');
    v.setPageMode('print');
    expect(content?.style.gap).toBe('16px');
    expect(v.pageCount).toBe(2);
    v.dispose();
  });
});
