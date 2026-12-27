// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { StrictMode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  OpenedFile,
  Platform,
  SlideAnimInfo,
  SlideCommand,
  SlideEditResult,
  SlideMediaInfo,
  SlideShapeInfo,
  SlideShowInfo,
  SlideTransitionInfo,
} from '@blueoffice/platform';
import {
  ALL_TRANSITIONS,
  advance,
  triggerEffects,
  playFrames,
  morphLayers,
  AudienceLink,
  rectsPolygon,
  BlueSlideEditor,
  crc32,
  effectFrames,
  filterClip,
  filterShape,
  effectsAt,
  fit,
  fromGrid,
  parseValue,
  stepDuration,
  transitionPlan,
  visibility,
  zipStore,
  type ShowPos,
  formatElapsed,
  fromEditorText,
  hexOf,
  constrainMove,
  isTypingKey,
  nudgeCommand,
  showAction,
  SlideController,
  step,
  toEditorText,
} from '../src';

afterEach(cleanup);

const TRANSITION: SlideTransitionInfo = {
  kind: 'fade',
  known: true,
  dir: null,
  durMs: 500,
  advanceOnClick: true,
  advanceAfterMs: null,
};

describe('show logic', () => {
  it('maps keys and steps through the deck', () => {
    expect(showAction('ArrowRight')).toBe('next');
    expect(showAction(' ')).toBe('next');
    expect(showAction('PageUp')).toBe('prev');
    expect(showAction('Escape')).toBe('exit');
    expect(showAction('b')).toBe('black');
    expect(showAction('x')).toBeNull();
    expect(step(2, 3, 'next')).toBe(3); // end-of-show screen
    expect(step(3, 3, 'next')).toBe(3);
    expect(step(0, 3, 'prev')).toBe(0);
    expect(step(1, 3, 'last')).toBe(2);
  });

  it('formats time and fits slides', () => {
    expect(formatElapsed(65_000)).toBe('01:05');
    expect(formatElapsed(3_723_000)).toBe('1:02:03');
    expect(fit({ width: 960, height: 540 }, { width: 800, height: 800 })).toEqual({
      width: 800,
      height: 450,
    });
    expect(fit({ width: 0, height: 0 }, { width: 1, height: 1 })).toEqual({ width: 0, height: 0 });
  });
});

describe('editing helpers', () => {
  it('converts line breaks between the engine and the text editor', () => {
    expect(toEditorText('a\u000bb\nc')).toBe('a b\nc');
    expect(fromEditorText('a b\r\nc')).toBe('a\u000bb\nc');
  });

  it('arrow keys move, resize and rotate like presentation programs do', () => {
    // An arrow moves by one step of the default grid (1/12 inch = 6 pt); Ctrl is the fine step.
    expect(nudgeCommand('ArrowLeft')).toEqual({
      cmd: 'transform',
      transform: { kind: 'move', dx: -6, dy: 0 },
      snap: false,
    });
    expect(nudgeCommand('ArrowDown', { ctrl: true })).toMatchObject({
      transform: { kind: 'move', dx: 0, dy: 1 },
    });
    // Shift+arrows resize: → wider, ← narrower, ↑ taller, ↓ shorter.
    expect(nudgeCommand('ArrowRight', { shift: true })).toMatchObject({
      transform: { kind: 'resize', handle: 'e', dx: 6, dy: 0 },
    });
    expect(nudgeCommand('ArrowLeft', { shift: true })).toMatchObject({
      transform: { kind: 'resize', handle: 'e', dx: -6, dy: 0 },
    });
    expect(nudgeCommand('ArrowUp', { shift: true })).toMatchObject({
      transform: { kind: 'resize', handle: 's', dx: 0, dy: 6 },
    });
    expect(nudgeCommand('ArrowDown', { shift: true, ctrl: true })).toMatchObject({
      transform: { kind: 'resize', handle: 's', dx: 0, dy: -1 },
    });
    // Alt+→ turns one object 15° clockwise: the pointer of the rotation handle at 15°.
    const turn = nudgeCommand('ArrowRight', { alt: true }, { cx: 100, cy: 100, rot: 0 });
    const tr = turn && turn.cmd === 'transform' ? turn.transform : null;
    expect(tr?.kind).toBe('rotate');
    if (tr?.kind === 'rotate') {
      const angle = (Math.atan2(tr.x - 100, 100 - tr.y) * 180) / Math.PI;
      expect(angle).toBeCloseTo(15, 6);
    }
    expect(nudgeCommand('ArrowUp', { alt: true }, { cx: 0, cy: 0, rot: 0 })).toBeNull();
    expect(nudgeCommand('ArrowRight', { alt: true })).toBeNull();
    expect(nudgeCommand('a')).toBeNull();
    // Shift+drag stays on the axis of the larger offset.
    expect(constrainMove(30, -4, true)).toEqual({ dx: 30, dy: 0 });
    expect(constrainMove(3, -40, true)).toEqual({ dx: 0, dy: -40 });
    expect(constrainMove(3, -40, false)).toEqual({ dx: 3, dy: -40 });
    expect(isTypingKey({ key: 'a', ctrlKey: false, metaKey: false, altKey: false })).toBe(true);
    expect(isTypingKey({ key: 'a', ctrlKey: true, metaKey: false, altKey: false })).toBe(false);
    expect(isTypingKey({ key: 'Enter', ctrlKey: false, metaKey: false, altKey: false })).toBe(
      false,
    );
    expect(hexOf('#c00000')).toBe('C00000');
    expect(hexOf('red')).toBeNull();
  });

  it('coalesces drag previews and serialises commands', async () => {
    const seen: SlideCommand[] = [];
    let release: () => void = () => {};
    const engine = {
      slideCommand: vi.fn(async (c: SlideCommand) => {
        seen.push(c);
        if (seen.length === 1) await new Promise<void>((r) => (release = r));
        return { slide: 0 } as SlideEditResult;
      }),
    };
    const results: SlideEditResult[] = [];
    const ctrl = new SlideController(
      engine as unknown as Platform['engine'],
      (r) => results.push(r),
      () => {},
    );
    ctrl.preview({ kind: 'move', dx: 1, dy: 0 }, true, 4);
    await waitFor(() => expect(seen).toHaveLength(1));
    for (const dx of [2, 3, 4]) ctrl.preview({ kind: 'move', dx, dy: 0 }, true, 4);
    release();
    await waitFor(() => expect(results).toHaveLength(2));
    // First preview, then only the latest one.
    expect(seen.map((c) => (c.cmd === 'transform' ? c.transform : null))).toEqual([
      { kind: 'move', dx: 1, dy: 0 },
      { kind: 'move', dx: 4, dy: 0 },
    ]);
    expect(results).toHaveLength(2);
  });
});

function fakePlatform() {
  let openHandler: ((f: OpenedFile) => void) | null = null;
  const saved: string[] = [];
  const st = {
    slide: 0,
    sel: [] as number[],
    notes: ['Ghi chú 1', 'Ghi chú 2', 'Ghi chú 3'],
    text: 'Tiêu đề',
    modified: false,
    editing: null as number | null,
    ts: [0, 0] as [number, number],
    clip: undefined as 'shapes' | 'slides' | undefined,
    emptyHit: false,
    clipboard: undefined as { text: string; png?: string } | undefined,
    transition: null as SlideTransitionInfo | null,
    animations: [] as SlideAnimInfo[],
    chart: false,
    media: [] as SlideMediaInfo[],
    /** The show data of slide 1 has one click step (an entrance). */
    showAnims: false,
  };
  const info = (name = 'Báo cáo.pptx') => ({
    name,
    pageCount: 3,
    pages: [0, 1, 2].map(() => ({ width: 960, height: 540 })),
    wordCount: 0,
    kind: 'slide' as const,
    macros: name.endsWith('.pptm'),
    // The engine reports the package variant by content type (CORE-FMT-001).
    variant: name.split('.').pop()?.toLowerCase(),
  });
  const shape = (): SlideShapeInfo => ({
    id: 7,
    name: 'Title 1',
    kind: st.chart ? 'chart' : 'shape',
    rect: { cx: 480, cy: 100, w: 600, h: 80, rot: 0 },
    text: st.text,
    placeholder: 'title',
    lockAspect: false,
    editableText: !st.chart,
  });
  const anim = (i: number, a: Partial<SlideAnimInfo>): SlideAnimInfo => ({
    index: i,
    shapeId: 7,
    shapeName: 'Title 1',
    effect: 'fade',
    class: 'entr',
    direction: null,
    trigger: 'onClick',
    delayMs: 0,
    durMs: 500,
    click: i + 1,
    startMs: 0,
    endMs: 500,
    rect: [180, 60, 600, 80],
    ...a,
  });
  const result = (): SlideEditResult => ({
    info: info(),
    slide: st.slide,
    selection: st.sel.map(shape),
    bounds: st.sel.length ? shape().rect : null,
    handles: st.sel.length
      ? [
          { kind: 'se', x: 780, y: 140 },
          { kind: 'rot', x: 480, y: 42 },
        ]
      : [],
    placeholders: [],
    dirty: [],
    slidesChanged: false,
    modified: st.modified,
    canUndo: st.modified,
    canRedo: false,
    format: {
      hasText: st.sel.length > 0,
      bold: false,
      italic: false,
      underline: false,
      size: 24,
      color: null,
      align: 'left',
      bullets: false,
      strike: false,
      highlight: null,
      font: null,
      numbering: false,
      level: 0,
      lineSpacing: null,
    },
    notes: st.notes[st.slide] ?? '',
    layouts: [],
    clip: st.clip,
    clipboard: st.clipboard,
    adjust: st.sel.length ? [{ index: 0, x: 300, y: 60 }] : [],
    textEdit:
      st.editing === null
        ? undefined
        : {
            id: st.editing,
            start: st.ts[0],
            end: st.ts[1],
            caret: st.ts[0] === st.ts[1] ? [200, 70, 200, 90] : null,
            rects: st.ts[0] === st.ts[1] ? [] : [{ cx: 220, cy: 80, w: 40, h: 20, rot: 0 }],
            rect: shape().rect,
            text: st.text,
          },
    transition: st.transition,
    animations: st.animations,
    media: st.media,
    chart:
      st.chart && st.sel.length
        ? {
            id: 7,
            kind: 'column',
            title: 'Doanh thu',
            legend: 'b',
            data: { categories: ['Q1', 'Q2'], series: [{ name: '2026', values: [1, 2] }] },
            embedded: true,
          }
        : undefined,
  });
  const showInfo = (slide: number): SlideShowInfo => ({
    slide,
    width: 960,
    height: 540,
    transition: slide === 1 ? { ...TRANSITION, kind: 'push', dir: 'u' } : null,
    layers: [
      { ids: [2], backdrop: true, page: { width: 960, height: 540, commands: [] } },
      { ids: [7], backdrop: false, page: { width: 960, height: 540, commands: [] } },
    ],
    animations: slide === 0 && st.showAnims ? [{ ...anim(0, {}), layer: 1 }] : [],
    clicks: slide === 0 && st.showAnims ? 1 : 0,
    media: [],
  });
  const engine = {
    backend: 'wasm',
    init: async () => {},
    open: vi.fn(async (_b: Uint8Array, name: string) => info(name)),
    getPage: async () => ({ width: 960, height: 540, commands: [] }),
    getGlyphOutlines: async () => [],
    getMedia: async () => new Uint8Array(),
    getSlideNotes: vi.fn(async (i: number) => st.notes[i] ?? ''),
    savePptx: vi.fn(async () => new Uint8Array([80, 75])),
    beginSave: vi.fn(async () => 1),
    markSaved: vi.fn(async () => {
      st.modified = false;
    }),
    exportPdf: async () => new Uint8Array([37]),
    slideCommand: vi.fn(async (c: SlideCommand) => {
      const keep = ['state', 'setText', 'formatText', 'textSelect', 'textHit', 'undo', 'redo'];
      // Spelling queries (CORE-SPELL-006) and the screen-reader outline (`slideOutline`) are
      // read-only: they leave the selection and text editing alone.
      if (!keep.includes(c.cmd) && !c.cmd.startsWith('slideSpell') && c.cmd !== 'slideOutline')
        st.editing = null;
      st.clipboard = undefined;
      if (c.cmd === 'hitTest') return { ...result(), hits: st.emptyHit ? [] : [7] };
      if (c.cmd === 'show') return { ...result(), show: showInfo(c.slide) };
      switch (c.cmd) {
        case 'copy':
        case 'copySlides':
          st.clip = c.cmd === 'copy' ? 'shapes' : 'slides';
          st.clipboard = { text: 'Tiêu đề', png: 'iVBORw0KGgo=' };
          break;
        case 'textSelect':
          st.editing = c.id ?? 7;
          st.ts = [c.start, c.end];
          break;
        case 'textHit':
          st.ts = [2, 2];
          break;
        case 'goTo':
          st.slide = c.slide;
          st.sel = [];
          break;
        case 'click':
          st.sel = [7];
          break;
        case 'select':
          st.sel = c.ids;
          break;
        case 'setText':
          st.text = c.text;
          if (c.sel) st.ts = c.sel;
          st.modified = true;
          break;
        case 'setNotes':
          st.notes[c.slide ?? st.slide] = c.text;
          st.modified = true;
          break;
        case 'delete':
          st.sel = [];
          st.modified = true;
          break;
        // Settings and queries leave the deck as it is.
        case 'state':
        case 'setIdentity':
        case 'setUiLanguage':
        case 'autoCorrect':
        case 'shapeBoxes':
        case 'slideOutline':
        case 'slideSpelling':
          break;
        case 'setTransition':
          st.transition =
            c.transition.kind === 'none'
              ? null
              : {
                  ...TRANSITION,
                  ...st.transition,
                  ...(c.transition.kind === 'keep' ? {} : { kind: c.transition.kind }),
                  ...(c.transition.durMs ? { durMs: c.transition.durMs } : {}),
                };
          st.modified = true;
          break;
        case 'addAnimation':
          st.animations = [
            ...st.animations,
            anim(st.animations.length, { effect: c.effect ?? 'fade', class: c.class ?? 'entr' }),
          ];
          st.modified = true;
          break;
        case 'setAnimation':
          st.animations = st.animations.map((a) =>
            a.index === c.index
              ? { ...a, trigger: c.trigger ?? a.trigger, durMs: c.durMs ?? a.durMs }
              : a,
          );
          st.modified = true;
          break;
        case 'removeAnimation':
          st.animations = st.animations
            .filter((a) => a.index !== c.index)
            .map((a, i) => ({ ...a, index: i }));
          st.modified = true;
          break;
        case 'insertChart':
          st.chart = true;
          st.sel = [7];
          st.modified = true;
          break;
        default:
          st.modified = true;
      }
      return result();
    }),
    slideInsertPicture: vi.fn(async () => result()),
  };
  const p = {
    kind: 'web',
    engine,
    files: {
      openFile: async () => ({ name: 'Báo cáo.pptx', bytes: new Uint8Array([1]) }),
      saveFile: async (_b: Uint8Array, n: string) => {
        saved.push(n);
        return n;
      },
    },
    print: { printPdf: async () => {} },
    clipboard: {
      writeItems: vi.fn(async () => {}),
      writeHtml: vi.fn(async () => {}),
      read: vi.fn(async () => ({})),
    },
    window: { setTitle: vi.fn(), openNew: async () => {} },
    shell: {
      recentFiles: async () => [],
      addRecentFile: async () => {},
      onOpenRequest: (h: (f: OpenedFile) => void) => {
        openHandler = h;
        return () => {};
      },
    },
  } as unknown as Platform;
  const cmds = () => engine.slideCommand.mock.calls.map((c) => c[0]);
  return { p, engine, saved, cmds, st, open: (f: OpenedFile) => openHandler?.(f) };
}

/** Opens the menu of ribbon command `id` and runs its entry `command`. */
async function pickFromMenu(id: string, command: string) {
  fireEvent.click(await screen.findByTestId(`${id}-menu`));
  fireEvent.click(
    await waitFor(() => {
      const el = document.querySelector(
        `[data-testid="${id}-menu-panel"] [data-command="${command}"]`,
      );
      if (!el) throw new Error(command);
      return el;
    }),
  );
}

async function openDeck(p: Platform, label = 'Mở') {
  fireEvent.click(screen.getByText(label));
  await screen.findByDisplayValue('Ghi chú 1');
  // The key handlers of that render are attached before a key is pressed.
  await act(async () => {});
}

describe('BlueSlideEditor', () => {
  it('warns about macros in a .pptm deck and dismisses the bar', async () => {
    const { p, open, engine } = fakePlatform();
    const base = engine.slideCommand.getMockImplementation()!;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) =>
      c.cmd === 'vbaProject'
        ? ({
            name: 'VBAProject',
            codePage: 1252,
            codePageSupported: true,
            modules: [{ name: 'Module1', kind: 'standard', source: 'Sub A()\nEnd Sub\n' }],
          } as never)
        : base(c),
    );
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    expect(screen.queryByTestId('macro-warning')).toBeNull();
    act(() => open({ name: 'Có macro.pptm', bytes: new Uint8Array([1]) }));
    const bar = await screen.findByTestId('macro-warning');
    expect(bar.textContent).toContain('macro');

    // "View macros" opens the read-only viewer with the engine's answer (CORE-VBA-002).
    fireEvent.click(within(bar).getByTestId('macro-warning-view'));
    const viewer = await screen.findByTestId('macro-viewer');
    const code = (await within(viewer).findByTestId('macro-viewer-code')) as HTMLTextAreaElement;
    expect(code.value).toBe('Sub A()\nEnd Sub\n');
    expect(code.readOnly).toBe(true);
    fireEvent.click(within(viewer).getByRole('button', { name: 'Đóng' }));
    await waitFor(() => expect(screen.queryByTestId('macro-viewer')).toBeNull());

    fireEvent.click(within(bar).getByTestId('macro-warning-dismiss'));
    await waitFor(() => expect(screen.queryByTestId('macro-warning')).toBeNull());
  });

  it('says that saving a changed signed deck removes its signatures', async () => {
    const { p, open } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    expect(screen.queryByTestId('signed-notice')).toBeNull();
    const bytes = new TextEncoder().encode('PK\x03\x04 _xmlsignatures/sig1.xml');
    act(() => open({ name: 'Ký.pptx', bytes }));
    const bar = await screen.findByTestId('signed-notice');
    expect(bar.textContent).toContain('gỡ các chữ ký');
    fireEvent.click(within(bar).getByRole('button'));
    await waitFor(() => expect(screen.queryByTestId('signed-notice')).toBeNull());
  });

  it('starts with a new presentation when the Start screen asks for a blank one', async () => {
    const made = (cmds: SlideCommand[]) => cmds.filter((c) => c.cmd === 'newDeck').length;
    const plain = fakePlatform();
    render(<BlueSlideEditor platform={plain.p} language="en-US" />);
    expect(screen.getByTestId('new-presentation')).toBeTruthy();
    expect(made(plain.cmds())).toBe(0);
    cleanup();
    const blank = fakePlatform();
    render(
      <StrictMode>
        <BlueSlideEditor platform={blank.p} language="en-US" startBlank />
      </StrictMode>,
    );
    await waitFor(() => expect(made(blank.cmds())).toBe(1));
  });

  it('opens a .ppsx slide show straight into the show (CORE-FMT-001)', async () => {
    const { p, open } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    expect(screen.queryByTestId('show-stage')).toBeNull();
    act(() => open({ name: 'Tự chạy.ppsx', bytes: new Uint8Array([1]) }));
    await screen.findByTestId('show-stage');
  });

  it('says what an old file had that is not shown, and that a damaged one was searched', async () => {
    const { p, engine, open } = fakePlatform();
    const base = engine.open.getMockImplementation()!;
    let lost = ['media'];
    engine.open.mockImplementation(async (b, name) => ({ ...(await base(b, name)), lost }));
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    const bar = await screen.findByTestId('lost-notice');
    expect(bar.textContent).toContain('sound and video files');
    expect(bar.textContent).not.toContain('damaged');
    lost = ['pptRecovered'];
    act(() => open({ name: 'old.ppt', bytes: new Uint8Array([1]) }));
    await waitFor(() =>
      expect(screen.getByTestId('lost-notice').textContent).toContain(
        'slides that had been deleted can be among them',
      ),
    );
    expect(screen.getByTestId('lost-notice').textContent).not.toContain('cannot show yet');
    fireEvent.click(screen.getByTestId('lost-notice').querySelector('button')!);
    expect(screen.queryByTestId('lost-notice')).toBeNull();
  });

  it('opens a template as a new deck and saves as another type (CORE-FMT-001)', async () => {
    const { p, cmds, saved, open } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    act(() => open({ name: 'Mẫu.potx', bytes: new Uint8Array([1]) }));
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'saveFormat', ext: 'pptx' }));
    await screen.findByText(/A new document was created from the template “Mẫu.potx”/);
    // Save as: pick the slide show type.
    fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
    const dialog = await screen.findByTestId('file-type-dialog');
    expect(dialog.textContent).toContain('Presentation template with macros (.potm)');
    fireEvent.click(screen.getByTestId('file-type-ppsx'));
    expect(screen.queryByTestId('file-type-warning')).toBeNull();
    fireEvent.click(screen.getByTestId('file-type-ok'));
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'saveFormat', ext: 'ppsx' }));
    await waitFor(() => expect(saved.at(-1)).toBe('Báo cáo.ppsx'));
  });

  it("saves a new deck in the organization's default format (ODF, BlueAdmin policy)", async () => {
    const { p, cmds, saved, open, engine } = fakePlatform();
    p.policy = {
      addins: 'ALL',
      vbaMacros: 'KEEP',
      blueScript: 'ALLOWED',
      digitalSignatures: 'ALLOWED',
      signatureTimestampUrl: null,
      externalSharing: 'ANYONE',
      linkMaxDays: 0,
      defaultFormats: { doc: 'odt', sheet: 'ods', slide: 'odp' },
    };
    const base = engine.slideCommand.getMockImplementation()!;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) =>
      c.cmd === 'exportFile' ? { ...(await base(c)), file: 'UEs=' } : base(c),
    );
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    // A template opens as a new, untitled deck.
    act(() => open({ name: 'Mẫu.potx', bytes: new Uint8Array([1]) }));
    await screen.findByText(/A new document was created from the template/);
    // The first save: the type first, OpenDocument selected, with what it keeps.
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    const odp = (await screen.findByTestId('file-type-odp')) as HTMLInputElement;
    expect(odp.checked).toBe(true);
    expect(screen.getByTestId('file-type-warning').textContent).toMatch(/speaker notes/);
    expect(saved).toHaveLength(0);
    fireEvent.click(screen.getByTestId('file-type-ok'));
    await waitFor(() => expect(saved.at(-1)).toMatch(/\.odp$/));
    expect(cmds()).toContainEqual({ cmd: 'exportFile', format: 'odp' });
    expect(engine.savePptx).not.toHaveBeenCalled();
    // Save again: the same type, no question.
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(saved).toHaveLength(2));
    expect(saved[1]).toMatch(/\.odp$/);
    expect(screen.queryByTestId('file-type-dialog')).toBeNull();
    // Save as .pptx: back to the presentation format.
    fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
    await screen.findByTestId('file-type-dialog');
    fireEvent.click(screen.getByTestId('file-type-pptx'));
    fireEvent.click(screen.getByTestId('file-type-ok'));
    await waitFor(() => expect(saved.at(-1)).toMatch(/\.pptx$/));
    expect(engine.savePptx).toHaveBeenCalled();
  }, 30_000);

  it('without an ODF policy, Save as offers no .odp', async () => {
    const { p } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
    await screen.findByTestId('file-type-dialog');
    expect(screen.queryByTestId('file-type-odp')).toBeNull();
  });

  it('warns that saving a macro deck as a macro-free type drops the macros', async () => {
    const { p, open, engine } = fakePlatform();
    // The engine keeps reporting the macro deck after the open.
    const base = engine.slideCommand.getMockImplementation()!;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) => {
      const r = await base(c);
      return { ...r, info: { ...r.info, name: 'Có macro.pptm', macros: true, variant: 'pptm' } };
    });
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    act(() => open({ name: 'Có macro.pptm', bytes: new Uint8Array([1]) }));
    await screen.findByTestId('macro-warning');
    fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
    await screen.findByTestId('file-type-dialog');
    // The macro-enabled type is preselected: no warning.
    expect(screen.queryByTestId('file-type-warning')).toBeNull();
    fireEvent.click(screen.getByTestId('file-type-pptx'));
    expect(screen.getByTestId('file-type-warning').textContent).toContain('macro');
    fireEvent.click(screen.getByTestId('file-type-cancel'));
    await waitFor(() => expect(screen.queryByTestId('file-type-dialog')).toBeNull());
  });

  it('opens a deck, shows thumbnails and notes, navigates and saves', async () => {
    const { p, engine, saved } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    expect(engine.open).toHaveBeenCalledWith(expect.any(Uint8Array), 'Báo cáo.pptx', undefined);
    expect(screen.getAllByRole('img', { name: /Slide \d \/ 3/ }).length).toBeGreaterThanOrEqual(3);
    fireEvent.keyDown(window, { key: 'ArrowDown' });
    await screen.findByDisplayValue('Ghi chú 2');
    expect(screen.getByText('Slide 2 / 3')).toBeTruthy();
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(saved).toEqual(['Báo cáo.pptx']));
    // The state whose bytes were written, not the one of now.
    await waitFor(() => expect(engine.markSaved).toHaveBeenCalledWith(1));
    expect(engine.beginSave.mock.invocationCallOrder[0]).toBeLessThan(
      engine.savePptx.mock.invocationCallOrder[0]!,
    );
  });

  it('runs the presenter view with next slide, notes and timer, Esc exits', async () => {
    const { p } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    fireEvent.keyDown(window, { key: 'F5', altKey: true });
    await screen.findByText('Next slide', { selector: 'h3' });
    expect(screen.getByText('00:00')).toBeTruthy();
    await screen.findByText('Ghi chú 1');
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await screen.findByText('Ghi chú 2');
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByText('Next slide', { selector: 'h3' })).toBeNull());
    await screen.findByDisplayValue('Ghi chú 2');
    expect(screen.getByText('Slide 2 of 3')).toBeTruthy();
  });

  it('shows slide comments and sends replies, resolve and new threads', async () => {
    const { p, engine, cmds } = fakePlatform();
    const base = engine.slideCommand.getMockImplementation()!;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) => ({
      ...(await base(c)),
      comments: [
        {
          id: '{C1}',
          done: false,
          comments: [
            { id: '{C1}', author: 'Nguyễn Văn An', date: '', text: 'Đổi màu tiêu đề' },
            { id: '{R1}', author: 'Trần Bình', date: '', text: 'Đã đổi' },
          ],
        },
      ],
    }));
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Xem lại' }));
    await screen.findByText('Hiện chú thích');
    fireEvent.click(document.querySelector('[data-command="review.comments"]')!);
    const thread = await screen.findByTestId('comment-thread');
    expect(thread.textContent).toContain('Đổi màu tiêu đề');
    expect(thread.textContent).toContain('Slide 1 / 3');
    const reply = screen.getByLabelText('Trả lời (Ctrl+Enter để gửi)');
    fireEvent.change(reply, { target: { value: 'Ok' } });
    fireEvent.keyDown(reply, { key: 'Enter', ctrlKey: true });
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'addComment', parent: '{C1}', text: 'Ok' }),
      ),
    );
    fireEvent.click(screen.getByText('Đánh dấu đã xử lý'));
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'resolveComment', id: '{C1}', done: true }),
    );
    const box = screen.getByLabelText('Nhập bình luận (Ctrl+Enter để gửi)');
    fireEvent.change(box, { target: { value: 'Thêm ảnh' } });
    fireEvent.click(screen.getByRole('button', { name: 'Bình luận mới' }));
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'addComment', text: 'Thêm ảnh' }),
      ),
    );
  });

  it('switches to the slide sorter and back', async () => {
    const { p } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'View' }));
    fireEvent.click(await screen.findByText('Slide Sorter'));
    const items = await screen.findAllByRole('img', { name: /Slide \d of 3/ });
    fireEvent.doubleClick(items[2]!.parentElement!);
    await screen.findByDisplayValue('Ghi chú 3');
  });

  it('selects, edits text with an IME composition, and runs arrange commands', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    expect(screen.getByTestId('handle-se')).toBeTruthy();

    // An arrow nudges the selection by a grid step (6 pt), Ctrl+arrow by a fine step.
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() =>
      expect(cmds()).toContainEqual({
        cmd: 'transform',
        transform: { kind: 'move', dx: 6, dy: 0 },
        snap: false,
      }),
    );
    fireEvent.keyDown(window, { key: 'ArrowRight', ctrlKey: true });
    await waitFor(() =>
      expect(cmds()).toContainEqual({
        cmd: 'transform',
        transform: { kind: 'move', dx: 1, dy: 0 },
        snap: false,
      }),
    );
    fireEvent.keyDown(window, { key: 'd', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'duplicate' }));

    // Double-click edits the text in place: caret on the canvas, IME composition,
    // typing sent live, shortcuts and Tab inside the text, Escape leaves.
    fireEvent.doubleClick(overlay);
    const ta = (await screen.findByTestId('slide-text-editor')) as HTMLTextAreaElement;
    expect(ta.value).toBe('Tiêu đề');
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'textSelect', id: 7, start: 7, end: 7 }),
    );
    await screen.findByTestId('text-caret');
    fireEvent.compositionStart(ta);
    fireEvent.keyDown(ta, { key: 'Escape', isComposing: true });
    expect(screen.getByTestId('slide-text-editor')).toBeTruthy();
    ta.value = 'Xin chào Việt Nam';
    fireEvent.compositionEnd(ta, { data: 'Nam' });
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'setText', id: 7, text: 'Xin chào Việt Nam', merge: true }),
      ),
    );
    fireEvent.keyDown(ta, { key: 'b', ctrlKey: true });
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'formatText', format: { kind: 'bold' } }),
    );
    // Tab changes the level at the start of a paragraph (inside it types a tab).
    ta.setSelectionRange(0, 0);
    fireEvent.keyDown(ta, { key: 'Tab' });
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'formatText', format: { kind: 'level', delta: 1 } }),
    );
    // A click inside the shape moves the caret through the engine.
    fireEvent.pointerDown(overlay, { button: 0, clientX: 0, clientY: 0, pointerId: 2 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 0, clientY: 0, pointerId: 2 });
    fireEvent.keyDown(ta, { key: 'Escape' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'textExit' }));
    expect(screen.queryByTestId('slide-text-editor')).toBeNull();
    await screen.findByTestId('status-modified');

    // Home › Arrange: bring to front; Delete removes the selection.
    await pickFromMenu('slide.arrange', 'arrange.front');
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'zOrder', to: 'front' }));
    fireEvent.keyDown(window, { key: 'Delete' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'delete' }));
    await waitFor(() => expect(screen.queryByTestId('selection-box')).toBeNull());
  });

  it('shows the shape / chart contextual tab while one is selected (CORE-UI-001)', async () => {
    const { p, st } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const ribbon = within(screen.getByTestId('ribbon'));
    const active = () =>
      ribbon.getAllByRole('tab').find((t) => t.getAttribute('aria-selected') === 'true')
        ?.textContent;
    expect(active()).toBe('Trang đầu');
    expect(ribbon.queryByRole('tab', { name: 'Hình' })).toBeNull();
    const overlay = screen.getByTestId('slide-overlay');
    const click = (x: number) => {
      fireEvent.pointerDown(overlay, { button: 0, clientX: x, clientY: 10, pointerId: 1 });
      fireEvent.pointerUp(overlay, { button: 0, clientX: x, clientY: 10, pointerId: 1 });
    };
    click(10);
    await screen.findByTestId('selection-box');
    // Selecting the shape shows its tab under "Công cụ hình"; Home stays (text formatting).
    await waitFor(() => expect(ribbon.getByRole('tab', { name: 'Hình' })).toBeTruthy());
    expect(document.querySelector('[data-context-group="shape"]')!.textContent).toContain(
      'Công cụ hình',
    );
    expect(active()).toBe('Trang đầu');
    fireEvent.mouseDown(ribbon.getByRole('tab', { name: 'Hình' }));
    await waitFor(() => expect(active()).toBe('Hình'));
    // Deselect, then select a chart: the chart tab appears and is activated.
    fireEvent.keyDown(window, { key: 'Escape' });
    st.sel = [];
    st.chart = true;
    click(12);
    await waitFor(() => expect(active()).toBe('Thiết kế biểu đồ'));
    expect(ribbon.queryByRole('tab', { name: 'Hình' })).toBeNull();
  });

  it('copies to the system clipboard and pastes internal copies, pictures and text', async () => {
    const { p, engine, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    fireEvent.keyDown(window, { key: 'c', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'copy' }));
    const write = p.clipboard.writeItems as unknown as ReturnType<typeof vi.fn>;
    await waitFor(() => expect(write).toHaveBeenCalled());
    const items = write.mock.calls[0]![0] as { text: string; html: string; png: Uint8Array };
    expect(items.text).toBe('Tiêu đề');
    expect(items.png).toBeInstanceOf(Uint8Array);
    const paste = (data: Record<string, string>, file?: File) => {
      const e = new Event('paste', { bubbles: true }) as Event & { clipboardData: unknown };
      e.clipboardData = {
        getData: (t: string) => data[t] ?? '',
        items: file ? [{ type: file.type, getAsFile: () => file }] : [],
      };
      act(() => {
        window.dispatchEvent(e);
      });
    };
    // Our own copy: the internal clipboard (full shapes).
    paste({ 'text/html': items.html, 'text/plain': items.text });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'paste' }));
    // Text from another program: a text box.
    paste({ 'text/plain': 'Từ chương trình khác' });
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'insertTextBox', text: 'Từ chương trình khác' }),
    );
    // A picture: inserted as a picture.
    paste({}, new File([new Uint8Array([137, 80, 78, 71])], 'a.png', { type: 'image/png' }));
    await waitFor(() => expect(engine.slideInsertPicture).toHaveBeenCalled());
    // In the slide panel Ctrl+C copies the slide.
    screen.getByTestId('thumb-1').focus();
    fireEvent.keyDown(screen.getByTestId('thumb-1'), { key: 'c', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'copySlides', indices: [0] }));
  });

  it('slide panel keys and typing on a selected shape behave like presentation programs', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    // Slide panel: Enter adds a slide, Ctrl+D duplicates the slide, Backspace deletes it,
    // Ctrl+↓ moves it down, Ctrl+Shift+↓ to the end.
    const thumb = screen.getByTestId('thumb-1');
    thumb.focus();
    fireEvent.keyDown(thumb, { key: 'Enter' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'addSlide' }));
    fireEvent.keyDown(thumb, { key: 'd', ctrlKey: true });
    // (The slide commands name the slides they act on: the selected ones, here the current one.)
    await waitFor(() =>
      expect(cmds()).toContainEqual(expect.objectContaining({ cmd: 'duplicateSlide' })),
    );
    expect(cmds()).not.toContainEqual({ cmd: 'duplicate' });
    fireEvent.keyDown(thumb, { key: 'ArrowDown', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'moveSlide', from: 0, to: 1 }));
    fireEvent.keyDown(thumb, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'moveSlide', from: 0, to: 2 }));
    fireEvent.keyDown(thumb, { key: 'Backspace' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'deleteSlide', index: 0 }));

    // On the slide: Ctrl+↓ is a fine nudge of the selected shape, not a slide move.
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    const moves = cmds().filter((c) => c.cmd === 'moveSlide').length;
    fireEvent.keyDown(window, { key: 'ArrowDown', ctrlKey: true });
    await waitFor(() =>
      expect(cmds()).toContainEqual({
        cmd: 'transform',
        transform: { kind: 'move', dx: 0, dy: 1 },
        snap: false,
      }),
    );
    expect(cmds().filter((c) => c.cmd === 'moveSlide')).toHaveLength(moves);
    // Shift+→ makes it wider.
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    await waitFor(() =>
      expect(cmds()).toContainEqual({
        cmd: 'transform',
        transform: { kind: 'resize', handle: 'e', dx: 6, dy: 0 },
        snap: false,
      }),
    );
    // Typing starts the text editing with the typed letter after the shape's text.
    fireEvent.keyDown(window, { key: 'x' });
    const ta = (await screen.findByTestId('slide-text-editor')) as HTMLTextAreaElement;
    expect(ta.value).toBe('Tiêu đềx');
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'setText', id: 7, text: 'Tiêu đềx', merge: true }),
      ),
    );
    // F2 leaves the text; Enter comes back with all of it selected.
    fireEvent.keyDown(ta, { key: 'F2' });
    await waitFor(() => expect(screen.queryByTestId('slide-text-editor')).toBeNull());
  });

  it('a click right after going to a slide hits that slide, not the one before', async () => {
    const { p, engine, cmds, st } = fakePlatform();
    const answer = engine.slideCommand.getMockImplementation()!;
    let arrive: () => void = () => undefined;
    const rect = { cx: 480, cy: 270, w: 960, h: 540, rot: 0 };
    engine.slideCommand.mockImplementation(async (c: SlideCommand) => {
      if (c.cmd === 'goTo') await new Promise<void>((r) => (arrive = r));
      const r = await answer(c);
      if (c.cmd !== 'shapeBoxes') return r;
      // Another shape in the same place on each slide.
      const id = st.slide === 0 ? 9 : 7;
      return { ...r, shapeBoxes: { tolerance: 2, shapes: [{ id, rect, boxes: [rect] }] } };
    });
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerMove(overlay, { clientX: 10, clientY: 10, pointerId: 1 });
    await waitFor(() => {
      fireEvent.pointerMove(overlay, { clientX: 10, clientY: 10, pointerId: 1 });
      expect(overlay.style.cursor).toBe('move');
    });
    fireEvent.click(screen.getByTestId('thumb-2'));
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    // Pressed while the engine is still on its way there.
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'goTo', slide: 1 }));
    act(() => arrive());
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'select', ids: [7] }));
    expect(cmds()).not.toContainEqual({ cmd: 'select', ids: [9] });
  });

  it('keys typed while a click beside everything is answered go into the empty placeholder', async () => {
    const { p, engine, cmds, st } = fakePlatform();
    const answer = engine.slideCommand.getMockImplementation()!;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) => ({
      ...(await answer(c)),
      placeholderShapes: st.sel.length ? [] : [7],
    }));
    st.text = '';
    st.emptyHit = true;
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    for (const key of 'Quý') fireEvent.keyDown(window, { key });
    const ta = (await screen.findByTestId('slide-text-editor')) as HTMLTextAreaElement;
    expect(ta.value).toBe('Quý');
    expect(cmds()).toContainEqual({ cmd: 'select', ids: [7] });
  });

  it('offers paste options after pasting copied shapes (undo + paste again)', async () => {
    const { p, engine, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    fireEvent.keyDown(window, { key: 'c', ctrlKey: true });
    const write = p.clipboard.writeItems as unknown as ReturnType<typeof vi.fn>;
    await waitFor(() => expect(write).toHaveBeenCalled());
    const items = write.mock.calls[0]![0] as { text: string; html: string };
    const e = new Event('paste', { bubbles: true }) as Event & { clipboardData: unknown };
    e.clipboardData = {
      getData: (t: string) => ({ 'text/html': items.html, 'text/plain': items.text })[t] ?? '',
      items: [],
    };
    act(() => {
      window.dispatchEvent(e);
    });
    fireEvent.click(await screen.findByTestId('paste-options'));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /Giữ nguyên định dạng gốc/ }));
    fireEvent.click(screen.getByTestId('paste-options'));
    const menu = screen.getByTestId('paste-options-menu');
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'paste', keepSource: true }));
    const at = cmds().findIndex((c) => c.cmd === 'paste' && 'keepSource' in c);
    expect(cmds()[at - 1]).toEqual({ cmd: 'undo' });
    // The menu opened again before that is answered stays open and shows the new mode.
    expect(screen.getByTestId('paste-options-menu')).toBe(menu);
    await waitFor(() =>
      expect(
        screen
          .getByRole('menuitemradio', { name: /Giữ nguyên định dạng gốc/ })
          .getAttribute('aria-checked'),
      ).toBe('true'),
    );
    expect(screen.getByTestId('paste-options-menu')).toBe(menu);
    fireEvent.click(screen.getByRole('menuitemradio', { name: /Dạng ảnh/ }));
    await waitFor(() => expect(engine.slideInsertPicture).toHaveBeenCalled());
    expect(cmds().filter((c) => c.cmd === 'undo')).toHaveLength(2);
  });

  it('selects with a marquee and cycles shapes with Tab', async () => {
    const { p, cmds, st } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    overlay.getBoundingClientRect = () =>
      ({ left: 0, top: 0, width: 960, height: 540, right: 960, bottom: 540 }) as DOMRect;
    st.emptyHit = true;
    fireEvent.pointerDown(overlay, { button: 0, clientX: 700, clientY: 400, pointerId: 1 });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'select', ids: [] }));
    fireEvent.pointerMove(overlay, { clientX: 900, clientY: 500, pointerId: 1 });
    await screen.findByTestId('marquee');
    fireEvent.pointerUp(overlay, { button: 0, clientX: 900, clientY: 500, pointerId: 1 });
    await waitFor(() =>
      expect(cmds()).toContainEqual({
        cmd: 'selectRect',
        rect: { x: 700, y: 400, w: 200, h: 100 },
        extend: false,
      }),
    );
    expect(screen.queryByTestId('marquee')).toBeNull();
    fireEvent.keyDown(window, { key: 'Tab' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'selectNext', back: false }));
    // Yellow adjust handle: dragging sends live adjust commands.
    st.emptyHit = false;
    fireEvent.pointerDown(overlay, { button: 0, clientX: 480, clientY: 100, pointerId: 3 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 480, clientY: 100, pointerId: 3 });
    const adj = await screen.findByTestId('adjust-0');
    fireEvent.pointerDown(adj, { button: 0, clientX: 300, clientY: 60, pointerId: 4 });
    fireEvent.pointerMove(overlay, { clientX: 330, clientY: 60, pointerId: 4 });
    fireEvent.pointerUp(overlay, { clientX: 340, clientY: 60, pointerId: 4 });
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'adjust', index: 0, x: 330, y: 60, merge: true }),
    );
    fireEvent.keyDown(window, { key: 'Tab', shiftKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'selectNext', back: true }));
  });

  it(
    'inserts library icons as SVG pictures named after the icon',
    { timeout: 40_000 },
    async () => {
      const { p, cmds } = fakePlatform();
      render(<BlueSlideEditor platform={p} language="vi-VN" />);
      await openDeck(p);
      fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
      fireEvent.click(await waitFor(() => document.querySelector('[data-command="insert.icon"]')!));
      await screen.findByRole('dialog', { name: 'Chèn biểu tượng' });
      fireEvent.change(await screen.findByTestId('icon-search'), { target: { value: 'lich' } });
      fireEvent.doubleClick(
        await screen.findByRole('gridcell', { name: 'Lịch' }, { timeout: 20_000 }),
      );
      await waitFor(() =>
        expect(cmds()).toContainEqual({
          cmd: 'pictureInsertSvg',
          data: expect.any(String),
          name: 'Lịch',
        }),
      );
      const sent = cmds().find((c) => c.cmd === 'pictureInsertSvg') as { data: string };
      const svg = new TextDecoder().decode(
        Uint8Array.from(atob(sent.data), (ch) => ch.charCodeAt(0)),
      );
      expect(svg.startsWith('<svg xmlns="http://www.w3.org/2000/svg"')).toBe(true);
      expect(svg).toContain('<title>Calendar</title>');
      fireEvent.keyDown(screen.getByTestId('icon-panel'), { key: 'Escape' });
      expect(screen.queryByTestId('icon-panel')).toBeNull();
    },
  );

  it('inserts symbols into the edited text, else into a new text box', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click(await waitFor(() => document.querySelector('[data-command="insert.symbol"]')!));
    const search = await screen.findByTestId('symbol-search');
    fireEvent.change(search, { target: { value: 'mũi tên phải' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'insertTextBox', text: '→' }));

    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    fireEvent.doubleClick(overlay);
    const ta = (await screen.findByTestId('slide-text-editor')) as HTMLTextAreaElement;
    ta.setSelectionRange(0, 0);
    fireEvent.keyDown(search, { key: 'Enter' });
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'setText', id: 7, text: '→Tiêu đề', merge: true }),
      ),
    );
  });

  it('a double-click whose second press overtakes the first one chooses the word', async () => {
    const { p, engine, cmds } = fakePlatform();
    const base = engine.slideCommand.getMockImplementation()!;
    const all = { cx: 0, cy: 0, w: 4000, h: 4000, rot: 0 };
    let release: (() => void) | null = null;
    let held = false;
    let open = false;
    engine.slideCommand.mockImplementation(async (c: SlideCommand) => {
      if (c.cmd === 'textSelect' && !held) {
        held = true;
        await new Promise<void>((done) => (release = done));
      }
      const r = await base(c);
      // Selecting the shape closes its text: a point finds no caret then.
      if (c.cmd === 'textSelect') open = true;
      if (c.cmd === 'select') open = false;
      if (c.cmd === 'textHit' && !open) return { ...r, textEdit: undefined };
      // Time for an editor of the first press to be drawn.
      if (c.cmd === 'textHit') await new Promise((done) => setTimeout(done, 50));
      if (c.cmd !== 'shapeBoxes') return r;
      const shape = { id: 7, rect: all, boxes: [all], text: all };
      return { ...r, shapeBoxes: { tolerance: 3, shapes: [shape] } };
    });
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const overlay = screen.getByTestId('slide-overlay');
    const at = { button: 0, clientX: 10, clientY: 10, pointerId: 1 };
    fireEvent.pointerMove(overlay, at);
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'shapeBoxes' }));
    await act(async () => {});
    fireEvent.pointerDown(overlay, at);
    fireEvent.pointerUp(overlay, at);
    await waitFor(() => expect(release).not.toBeNull());
    // The second press comes before the first one has asked for its caret.
    fireEvent.pointerDown(overlay, at);
    fireEvent.pointerUp(overlay, at);
    fireEvent.doubleClick(overlay, at);
    await act(async () => release!());
    await screen.findByTestId('slide-text-editor');
    await act(() => new Promise((done) => setTimeout(done, 300)));
    const ta = screen.getByTestId('slide-text-editor') as HTMLTextAreaElement;
    expect(ta.value.slice(ta.selectionStart, ta.selectionEnd)).toBe('Tiêu');
  });

  it('edits notes, inserts shapes and adds slides', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    const notes = screen.getByTestId('notes-editor');
    fireEvent.change(notes, { target: { value: 'Ghi chú đã sửa' } });
    fireEvent.blur(notes);
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'setNotes', slide: 0, text: 'Ghi chú đã sửa' }),
    );
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    // The button arms the drawing pointer; Enter puts the shape in the middle of the slide.
    await pickFromMenu('insert.shapes', 'insert.ellipse');
    expect(cmds()).not.toContainEqual({ cmd: 'insertShape', preset: 'ellipse' });
    fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'insertShape', preset: 'ellipse' }));
    fireEvent.keyDown(window, { key: 'm', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'addSlide' }));
    // Drag a thumbnail onto another to reorder.
    const t1 = screen.getByTestId('thumb-1');
    const t3 = screen.getByTestId('thumb-3');
    await act(async () => {
      fireEvent.dragStart(t1);
    });
    await act(async () => {
      fireEvent.dragOver(t3);
    });
    await act(async () => {
      fireEvent.drop(t3);
    });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'moveSlide', from: 0, to: 2 }));
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'undo' }));
  });
});

/** In-memory window channels: every bus of a name hears the others. */
function memoryChannels() {
  const subs = new Map<string, Set<(m: unknown) => void>>();
  const sent: unknown[] = [];
  const channel = (name: string) => {
    const mine = new Set<(m: unknown) => void>();
    let set = subs.get(name);
    if (!set) subs.set(name, (set = new Set()));
    const all = set;
    return {
      post: (m: unknown) => {
        sent.push(m);
        for (const f of all) if (!mine.has(f)) f(m);
      },
      onMessage: (f: (m: unknown) => void) => {
        mine.add(f);
        all.add(f);
        return () => {
          mine.delete(f);
          all.delete(f);
        };
      },
      close: () => {
        for (const f of mine) all.delete(f);
      },
    };
  };
  return { channel, sent };
}

describe('audience screen', () => {
  it('opens a second window and keeps it on the presenter slide', async () => {
    const { channel, sent } = memoryChannels();
    const opened: string[] = [];
    const presenter = {
      channel,
      window: { openNew: async (u: string) => void opened.push(u), setTitle: () => {} },
    } as unknown as Platform;
    const link = new AudienceLink(presenter, async () => ({
      name: 'a.pptx',
      bytes: new Uint8Array([80, 75, 3]),
    }));
    await link.start(1);
    expect(opened[0]).toMatch(/^\?app=slide&audience=audience-/);
    const id = decodeURIComponent(opened[0]!.split('audience=')[1]!);

    // The audience window (same editor with `audience`) asks for the deck.
    const { p, engine } = fakePlatform();
    const audiencePlatform = { ...p, channel } as Platform;
    render(<BlueSlideEditor platform={audiencePlatform} language="vi-VN" audience={id} />);
    await waitFor(() =>
      expect(engine.open).toHaveBeenCalledWith(new Uint8Array([80, 75, 3]), 'a.pptx'),
    );
    expect(sent).toContainEqual({ type: 'hello' });
    await screen.findByRole('img', { name: 'Slide 2 / 3' });
    act(() => link.update(2, false, false));
    await screen.findByRole('img', { name: 'Slide 3 / 3' });
    act(() => link.update(2, true, false));
    await waitFor(() => expect(screen.queryByRole('img', { name: /Slide/ })).toBeNull());
    act(() => link.update(2, false, true));
    await screen.findByText('Kết thúc trình chiếu');
    link.stop();
  });
});

describe('slide show playback', () => {
  const W = 960;
  const H = 540;
  const a = (x: Partial<SlideAnimInfo>): SlideAnimInfo => ({
    index: 0,
    shapeId: 4,
    shapeName: 'Shape',
    effect: 'fade',
    class: 'entr',
    direction: null,
    trigger: 'onClick',
    delayMs: 0,
    durMs: 500,
    click: 1,
    startMs: 0,
    endMs: 500,
    rect: [96, 54, 192, 108],
    layer: 1,
    ...x,
  });
  const show = (animations: SlideAnimInfo[]): SlideShowInfo => ({
    slide: 0,
    width: W,
    height: H,
    transition: null,
    layers: [0, 1, 2].map((i) => ({
      ids: [i],
      backdrop: i === 0,
      page: { width: W, height: H, commands: [] },
    })),
    animations,
    clicks: Math.max(0, ...animations.map((x) => x.click)),
    media: [],
  });

  it('hides entering shapes until their click and exiting ones after it', () => {
    const s = show([
      a({ layer: 1 }),
      a({ layer: 2, class: 'exit', click: 2, index: 1 }),
      a({ layer: 1, class: 'emph', click: 2, index: 2 }),
    ]);
    expect(visibility(s, -1)).toEqual([true, false, true]);
    expect(visibility(s, 0)).toEqual([true, false, true]);
    expect(visibility(s, 1)).toEqual([true, true, true]);
    expect(visibility(s, 2)).toEqual([true, true, false]);
    expect(effectsAt(s, 2).map((e) => [e.layer, e.visibleAfter])).toEqual([
      [2, false],
      [1, null],
    ]);
    expect(stepDuration(s, 1)).toBe(500);
  });

  it('builds keyframes for fly-in, wipe, appear, exits and unknown effects', () => {
    expect(effectFrames(a({ effect: 'flyIn', direction: 'l' }), W, H)[0]).toMatchObject({
      transform: 'translate(-30%, 0)',
    });
    expect(effectFrames(a({ effect: 'flyIn', direction: 'b' }), W, H)[0]).toMatchObject({
      transform: 'translate(0, 90%)',
    });
    // Wipe from the top: the shape box opens downwards.
    const w = effectFrames(a({ effect: 'wipe', direction: 't' }), W, H);
    expect(w[0]).toMatchObject({ clipPath: 'inset(10% 70% 90% 10%)' });
    expect(w[1]).toMatchObject({ clipPath: 'inset(10% 70% 70% 10%)' });
    expect(effectFrames(a({ effect: 'appear' }), W, H).at(-1)).toMatchObject({ opacity: 1 });
    const out = effectFrames(a({ effect: 'fade', class: 'exit' }), W, H);
    expect(out[0]).toMatchObject({ opacity: 1 });
    expect(out[1]).toMatchObject({ opacity: 0 });
    // Not modelled: entrance plays as a fade, emphasis as a pulse.
    expect(effectFrames(a({ effect: 'other' }), W, H)).toEqual([{ opacity: 0 }, { opacity: 1 }]);
    expect(effectFrames(a({ class: 'emph', effect: 'other' }), W, H)).toHaveLength(3);
  });

  // source: ECMA-376 Part 1, §19.3.1 transition effects and [MS-PPTX] p14 / p15 — every transition of
  // the picker, with each variant, has playable frames: a polygon keeps its point count from frame
  // to frame (so it interpolates), offsets grow within 0..1 and the incoming slide ends fully shown.
  it('plans a playable animation for every transition and variant', () => {
    const VARIANTS: Record<string, string[]> = {
      cut: ['smooth', 'black'],
      fade: ['smooth', 'black'],
      push: ['l', 'u', 'r', 'd'],
      wipe: ['l', 'u', 'r', 'd'],
      split: ['horz', 'vert', 'horzIn', 'vertIn'],
      cover: ['l', 'rd'],
      pull: ['r', 'lu'],
      randomBar: ['horz', 'vert'],
      blinds: ['horz', 'vert'],
      checker: ['horz', 'vert'],
      comb: ['horz', 'vert'],
      strips: ['lu', 'ru', 'ld', 'rd'],
      wheel: ['1', '4', '8'],
      wheelReverse: ['2'],
      zoom: ['in', 'out'],
      reveal: ['l', 'rBlack'],
      ripple: ['center', 'rd'],
      glitter: ['l', 'd', 'rHex'],
      shred: ['stripIn', 'stripOut', 'rectangleIn', 'rectangleOut'],
      cube: ['l', 'u', 'r', 'd'],
      box: ['l', 'd'],
      doors: ['horz', 'vert'],
      window: ['horz'],
      warp: ['in', 'out'],
      flythrough: ['in', 'outBounce'],
    };
    const info = (kind: string, dir: string | null): SlideTransitionInfo => ({
      kind,
      known: true,
      dir,
      durMs: 900,
      advanceOnClick: true,
      advanceAfterMs: null,
    });
    const points = (v: unknown) =>
      typeof v === 'string' && v.startsWith('polygon(') ? v.split(',').length : null;
    expect(ALL_TRANSITIONS.length).toBe(56);
    for (const kind of ALL_TRANSITIONS) {
      for (const dir of VARIANTS[kind] ?? [null]) {
        const p = transitionPlan(info(kind, dir), 3);
        const label = `${kind} ${dir ?? ''}`;
        if (kind === 'cut' && dir === 'smooth') {
          expect(p.duration, label).toBe(0);
          continue;
        }
        expect(p.duration, label).toBe(900);
        expect(p.incoming ?? p.outgoing, label).not.toBeNull();
        for (const frames of [p.incoming, p.outgoing]) {
          if (!frames) continue;
          expect(frames.length, label).toBeGreaterThanOrEqual(2);
          const offs = frames.map((f) => f.offset).filter((o) => o !== undefined) as number[];
          for (let i = 0; i < offs.length; i++) {
            expect(offs[i], label).toBeGreaterThanOrEqual(i ? (offs[i - 1] ?? 0) : 0);
            expect(offs[i], label).toBeLessThanOrEqual(1);
          }
          const clips = frames.map((f) => f.clipPath).filter((c) => c !== undefined);
          if (clips.length) {
            expect(clips.length, label).toBe(frames.length);
            const kinds = new Set(clips.map((c) => String(c).split('(')[0]));
            expect(kinds.size, label).toBe(1);
            expect(new Set(clips.map(points)).size, label).toBe(1);
          }
        }
        const last = p.incoming?.at(-1);
        if (last && 'opacity' in last) expect(last.opacity, label).toBe(1);
        if (last && typeof last.transform === 'string') {
          expect(last.transform, label).not.toMatch(/scale\((0|0\.\d+)\)$/);
        }
      }
    }
    // source: an exported video of the reference application (frames in the middle of each):
    // what the new slide covers of these points (left, top, right, bottom) a quarter of the way.
    const sides: [number, number][] = [
      [0.02, 0.5],
      [0.5, 0.02],
      [0.98, 0.5],
      [0.5, 0.98],
    ];
    const corners: [number, number][] = [
      [0.02, 0.02],
      [0.98, 0.02],
      [0.98, 0.98],
      [0.02, 0.98],
    ];
    const covered = (kind: string, dir: string, at: [number, number][], q = 0.25) => {
      const f = transitionPlan(info(kind, dir)).incoming ?? [];
      const read = (v: unknown) => (String(v).match(/-?[\d.]+(?=%)/g) ?? []).map((n) => +n / 100);
      const [a, b] = [read(f[0]?.clipPath), read(f.at(-1)?.clipPath)];
      const v = a.map((n, i) => n + ((b[i] ?? 0) - n) * q);
      if (String(f[0]?.clipPath).startsWith('inset')) {
        const [t = 0, r = 0, bot = 0, l = 0] = v;
        return at.map(([x, y]) => (x > l && x < 1 - r && y > t && y < 1 - bot ? 1 : 0)).join('');
      }
      const inside = ([x, y]: [number, number]) => {
        let on = false;
        for (let i = 0, j = v.length - 2; i < v.length; j = i, i += 2) {
          const [xi = 0, yi = 0, xj = 0, yj = 0] = [v[i], v[i + 1], v[j], v[j + 1]];
          if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) on = !on;
        }
        return on ? 1 : 0;
      };
      return at.map(inside).join('');
    };
    for (const [dir, want] of [
      ['l', '0010'],
      ['u', '0001'],
      ['r', '1000'],
      ['d', '0100'],
    ] as const)
      expect(covered('wipe', dir, sides), `wipe ${dir}`).toBe(want);
    for (const [dir, want] of [
      ['lu', '0010'],
      ['ru', '0001'],
      ['rd', '1000'],
      ['ld', '0100'],
    ] as const)
      expect(covered('strips', dir, corners), `strips ${dir}`).toBe(want);
    expect(covered('zoom', 'in', sides)).toBe('1111');
    expect(covered('zoom', 'in', [[0.5, 0.5]], 0.9)).toBe('0');
    expect(covered('zoom', 'out', [...sides, [0.5, 0.5]])).toBe('00001');
    // The first and second row, then the first and second column, at both ends.
    const rows: [number, number][] = [
      [0.02, 0.07],
      [0.98, 0.07],
      [0.02, 0.21],
      [0.98, 0.21],
    ];
    expect(covered('comb', 'horz', rows)).toBe('1001');
    const cols: [number, number][] = [
      [0.05, 0.02],
      [0.05, 0.98],
      [0.15, 0.02],
      [0.15, 0.98],
    ];
    expect(covered('comb', 'vert', cols)).toBe('0110');
    // Push and Cover come from the side opposite to where they go; Uncover leaves that way.
    for (const [dir, from, to] of [
      ['l', 'translate(100%, 0%)', 'translate(-100%, 0%)'],
      ['u', 'translate(0%, 100%)', 'translate(0%, -100%)'],
      ['r', 'translate(-100%, 0%)', 'translate(100%, 0%)'],
      ['d', 'translate(0%, -100%)', 'translate(0%, 100%)'],
      ['lu', 'translate(100%, 100%)', 'translate(-100%, -100%)'],
    ] as const) {
      expect(transitionPlan(info('push', dir)).incoming?.[0]?.transform).toBe(from);
      expect(transitionPlan(info('push', dir)).outgoing?.at(-1)?.transform).toBe(to);
      expect(transitionPlan(info('cover', dir)).incoming?.[0]?.transform).toBe(from);
      expect(transitionPlan(info('pull', dir)).outgoing?.at(-1)?.transform).toBe(to);
    }
    // Pieces: six blinds grow from nothing to the whole slide.
    const blinds = transitionPlan(info('blinds', 'horz')).incoming ?? [];
    const strips = (p: number) =>
      Array.from({ length: 6 }, (_, i): [number, number, number, number] => [
        0,
        i / 6,
        1,
        (i + p) / 6,
      ]);
    expect(blinds[0]?.clipPath).toBe(rectsPolygon(strips(0)));
    expect(blinds.at(-1)?.clipPath).toBe(rectsPolygon(strips(1)));
    expect(transitionPlan(info('circle', null)).incoming?.at(-1)).toEqual({
      clipPath: 'circle(72% at 50% 50%)',
    });
    // Random picks one effect by the seed (the slide index); dissolving is deterministic too.
    expect(transitionPlan(info('random', null), 1)).toEqual(transitionPlan(info('push', null), 1));
    expect(transitionPlan(info('dissolve', null), 4)).toEqual(
      transitionPlan(info('dissolve', null), 4),
    );
    expect(transitionPlan(info('dissolve', null), 4)).not.toEqual(
      transitionPlan(info('dissolve', null), 5),
    );
    // Page curl and the other presets lift the outgoing slide over the incoming one.
    expect(transitionPlan(info('pageCurlSingle', 'l')).outgoingOnTop).toBe(true);
  });

  // source: [MS-PPTX] p159:morph — a shape moving from box (100, 100, 50×50, 0°) to (300, 200,
  // 100×50, 90°) on a 1000 × 500 pt slide: the old drawing is carried to the new box and the new
  // drawing from the old one, both through the same box halfway.
  it('morphs matched shapes between their boxes and fades the others', () => {
    const page = { width: 1000, height: 500, commands: [] };
    const layers = morphLayers(
      {
        fromBackdrop: page,
        toBackdrop: page,
        pairs: [
          {
            from: [100, 100, 50, 50, 0],
            to: [300, 200, 100, 50, 90],
            fromPage: page,
            toPage: page,
          },
        ],
        gone: [page],
        new: [page, page],
        option: 'byObject',
      },
      1000,
      500,
    );
    // Backdrops, one gone shape, the pair drawn twice, two new shapes.
    expect(layers).toHaveLength(7);
    const [from, to] = [layers[3]?.frames ?? [], layers[4]?.frames ?? []];
    expect(from[0]).toMatchObject({ opacity: 1, transformOrigin: '10% 20%' });
    expect(from.at(-1)).toMatchObject({
      opacity: 0,
      transform: 'translate(20%, 20%) rotate(90deg) scale(2, 1) rotate(0deg)',
    });
    expect(to[0]).toMatchObject({
      opacity: 0,
      transformOrigin: '30% 40%',
      transform: 'translate(-20%, -20%) rotate(0deg) scale(0.5, 1) rotate(-90deg)',
    });
    expect(to.at(-1)).toMatchObject({
      opacity: 1,
      transform: 'translate(0%, 0%) rotate(90deg) scale(1, 1) rotate(-90deg)',
    });
    // Halfway (k = 0.35): both stand for the box (170, 135, 67.5×50, 31.5°).
    expect(from[1]?.transform).toBe(
      'translate(7%, 7%) rotate(31.5deg) scale(1.35, 1) rotate(0deg)',
    );
    expect(to[1]?.transform).toBe(
      'translate(-13%, -13%) rotate(31.5deg) scale(0.675, 1) rotate(-90deg)',
    );
    expect(layers[0]?.frames).toEqual([{ opacity: 1 }, { opacity: 0 }]);
    expect(layers[6]?.frames).toEqual([{ opacity: 0 }, { opacity: 1 }]);
  });

  // source: ECMA-376 Part 1, §19.5 behaviours as the engine reads them (tracks) — sampled into
  // keyframes of the shape's layer: positions in slide fractions from the shape's centre, spins,
  // motion paths, filters as clip polygons inside the shape box.
  it('samples effect behaviours into keyframes', () => {
    const W = 1000;
    const H = 500;
    const anim = (cls: 'entr' | 'exit' | 'emph' | 'path', tracks: unknown[]): SlideAnimInfo => ({
      index: 0,
      shapeId: 4,
      shapeName: 'A',
      effect: 'other',
      class: cls,
      direction: null,
      trigger: 'onClick',
      delayMs: 0,
      durMs: 1000,
      click: 1,
      startMs: 0,
      endMs: 1000,
      rect: [400, 200, 100, 50],
      play: { durMs: 1000, tracks: tracks as NonNullable<SlideAnimInfo['play']>['tracks'] },
    });
    const t = { beginMs: 0, durMs: 1000, repeat: 1, autoRev: false, hold: true };
    const show = { ...t, durMs: 1, kind: 'set', attr: 'style.visibility', value: 'visible' };
    // Fly in from the left: the centre (0.45) comes from x = −0.05.
    const fly = playFrames(
      anim('entr', [
        show,
        {
          ...t,
          kind: 'anim',
          attr: 'ppt_x',
          keys: [
            [0, -0.05],
            [1, 0.45],
          ],
          discrete: false,
        },
      ]),
      W,
      H,
    )!;
    expect(fly[0]).toMatchObject({
      opacity: 1,
      transform: 'translate(-50%, 0%) rotate(0deg) scale(1, 1)',
      transformOrigin: '45% 45%',
    });
    expect(fly.at(-1)).toMatchObject({ transform: 'translate(0%, 0%) rotate(0deg) scale(1, 1)' });
    // Fade out: from shown to gone, then hidden.
    const out = playFrames(
      anim('exit', [
        { ...t, kind: 'filter', filter: 'fade', entering: false },
        { ...t, beginMs: 999, durMs: 1, kind: 'set', attr: 'style.visibility', value: 'hidden' },
      ]),
      W,
      H,
    )!;
    expect(out[0]?.opacity).toBe(1);
    expect(out[12]?.opacity).toBe(0.5);
    expect(out.at(-1)?.opacity).toBe(0);
    // Spin a full turn: half a turn halfway; a line right a quarter of the slide; grow 150 %.
    expect(
      playFrames(anim('emph', [{ ...t, kind: 'rotate', by: 360 }]), W, H)?.[12]?.transform,
    ).toBe('translate(0%, 0%) rotate(180deg) scale(1, 1)');
    expect(
      playFrames(
        anim('path', [
          {
            ...t,
            kind: 'motion',
            points: [
              [0, 0],
              [0.25, 0],
            ],
          },
        ]),
        W,
        H,
      )?.at(-1)?.transform,
    ).toBe('translate(25%, 0%) rotate(0deg) scale(1, 1)');
    expect(
      playFrames(anim('emph', [{ ...t, kind: 'scale', from: [1, 1], to: [1.5, 1.5] }]), W, H)?.at(
        -1,
      )?.transform,
    ).toBe('translate(0%, 0%) rotate(0deg) scale(1.5, 1.5)');
    // The wipe that starts from the top edge, `wipe(up)`, inside the shape box (x 0.4..0.5,
    // y 0.4..0.5): nothing first, the whole box last.
    const wipe = playFrames(
      anim('entr', [show, { ...t, kind: 'filter', filter: 'wipe(up)', entering: true }]),
      W,
      H,
    )!;
    expect(wipe[0]?.clipPath).toBe(rectsPolygon([[0.4, 0.4, 0.5, 0.4]]));
    expect(wipe.at(-1)?.clipPath).toBe(rectsPolygon([[0.4, 0.4, 0.5, 0.5]]));
    // Every filter keeps one polygon shape from frame to frame.
    for (const f of [
      'blinds(vertical)',
      'checkerboard(down)',
      'barn(inVertical)',
      'box(out)',
      'circle(in)',
      'diamond(out)',
      'plus(in)',
      'wedge',
      'wheel(4)',
      'strips(upLeft)',
      'randombar(horizontal)',
      'dissolve',
      'slide(fromLeft)',
    ]) {
      const fr = playFrames(
        anim('entr', [show, { ...t, kind: 'filter', filter: f, entering: true }]),
        W,
        H,
      )!;
      expect(new Set(fr.map((x) => String(x.clipPath).split(',').length)).size, f).toBe(1);
    }
    // What a filter has brought in at a quarter of the way, by its area and whether the middle of
    // the top edge, the left edge, the centre and the top left corner are in, as measured in the
    // frames of an exported show.
    const inside = (filter: string, x: number, y: number) =>
      filterShape(filter, 0.25).filter((poly) =>
        poly.reduce((odd, [x1, y1], i) => {
          const [x0, y0] = poly.at(i - 1) ?? [0, 0];
          return y1 > y !== y0 > y && x < ((x0 - x1) * (y - y1)) / (y0 - y1) + x1 ? !odd : odd;
        }, false),
      ).length %
        2 ===
      1;
    const spots: [string, boolean, boolean, boolean, boolean][] = [
      ['wipe(up)', true, false, false, true],
      ['wipe(down)', false, false, false, false],
      ['wipe(left)', false, true, false, true],
      ['wipe(right)', false, false, false, false],
      ['box(in)', true, true, false, true],
      ['box(out)', false, false, true, false],
      ['circle(in)', false, false, false, true],
      ['circle(out)', false, false, true, false],
      ['diamond(in)', false, false, false, true],
      ['plus(in)', false, false, false, true],
      ['plus(out)', true, true, true, false],
      ['strips(downRight)', false, false, false, true],
      ['strips(upLeft)', false, false, false, false],
      ['barn(inVertical)', false, true, false, true],
      ['barn(outVertical)', true, false, true, false],
      ['wedge', true, false, false, false],
    ];
    for (const [f, top, left, centre, corner] of spots) {
      expect(
        [
          inside(f, 0.49, 0.02),
          inside(f, 0.02, 0.49),
          inside(f, 0.49, 0.495),
          inside(f, 0.02, 0.05),
        ],
        f,
      ).toEqual([top, left, centre, corner]);
    }
    // An exit takes away the same part: the rest of the box stays.
    const gone = filterClip('wipe(left)', 0.25, [0, 0, 1, 1], false);
    expect(gone).toBe(
      'polygon(evenodd, 0% 0%, 100% 0%, 100% 100%, 0% 100%, 0% 0%, ' +
        '0% 0%, 25% 0%, 25% 100%, 0% 100%, 0% 0%, 0% 0%)',
    );
    // No behaviours: the old frames.
    expect(playFrames({ ...anim('entr', []), play: undefined }, W, H)).toBeNull();
  });

  // source: ECMA-376 Part 1, §19.5.29 repeatCount and §19.5.65 interactive sequences — a repeated
  // effect plays one run `repeat` times (endless until the next click); a trigger's effects are not
  // click steps and keep their shape hidden until the trigger is clicked.
  it('repeats effects and keeps trigger effects out of the click steps', () => {
    const base: SlideAnimInfo = {
      index: 0,
      shapeId: 4,
      shapeName: 'A',
      effect: 'spin',
      class: 'emph',
      direction: null,
      trigger: 'onClick',
      delayMs: 0,
      durMs: 400,
      click: 1,
      startMs: 0,
      endMs: 1200,
      rect: [0, 0, 10, 10],
      layer: 1,
      repeat: 3,
      triggerShape: null,
    };
    const show = {
      slide: 0,
      width: 100,
      height: 100,
      transition: null,
      layers: [],
      clicks: 1,
      media: [],
      animations: [
        base,
        { ...base, index: 1, repeat: 0, startMs: 1200, endMs: 1600 },
        {
          ...base,
          index: 2,
          effect: 'zoom',
          class: 'entr',
          layer: 2,
          click: 1,
          startMs: 0,
          endMs: 500,
          repeat: 1,
          triggerShape: 9,
        },
      ],
    } as unknown as SlideShowInfo;
    const fx = effectsAt(show, 1);
    expect(fx.map((e) => [e.layer, e.duration, e.iterations])).toEqual([
      [1, 400, 3],
      [1, 400, Infinity],
    ]);
    expect(stepDuration(show, 1)).toBe(1600);
    expect(triggerEffects(show, 9).map((e) => [e.layer, e.visibleAfter])).toEqual([[2, true]]);
    // The trigger's shape starts hidden and stays hidden through the click steps.
    expect(visibility(show, 1)[2]).toBe(false);
  });

  it('plans transitions and steps through clicks, slides and the end screen', () => {
    const t = (kind: string, dir: string | null = null): SlideTransitionInfo => ({
      kind,
      known: true,
      dir,
      durMs: 700,
      advanceOnClick: true,
      advanceAfterMs: null,
    });
    const push = transitionPlan(t('push', 'u'));
    expect(push.incoming?.[0]).toEqual({ transform: 'translate(0%, 100%)' });
    expect(push.outgoing?.[1]).toEqual({ transform: 'translate(0%, -100%)' });
    expect(transitionPlan(t('wipe', 'r')).incoming?.[0]).toEqual({
      clipPath: 'inset(0% 100% 0% 0%)',
    });
    expect(transitionPlan(t('pull', 'l')).outgoingOnTop).toBe(true);
    expect(transitionPlan(t('cut')).duration).toBe(0);
    expect(transitionPlan({ ...t('dissolve'), known: false }).incoming).toEqual([
      { opacity: 0 },
      { opacity: 1 },
    ]);
    const clicks = (i: number) => [2, 0, 1][i] ?? 0;
    let pos: ShowPos = { slide: 0, click: 0, enter: 'transition' };
    const seen: string[] = [];
    for (let i = 0; i < 6; i++) {
      pos = advance(pos, 'next', 3, clicks);
      seen.push(`${pos.slide}.${pos.click}.${pos.enter}`);
    }
    expect(seen).toEqual([
      '0.1.click',
      '0.2.click',
      '1.0.transition',
      '2.0.transition',
      '2.1.click',
      '3.0.transition',
    ]);
    expect(advance(pos, 'prev', 3, clicks)).toEqual({ slide: 2, click: 1, enter: 'jump' });
    expect(advance({ slide: 2, click: 0, enter: 'jump' }, 'prev', 3, clicks)).toEqual({
      slide: 1,
      click: 0,
      enter: 'jump',
    });
  });

  it('writes a stored zip and reads chart numbers', () => {
    expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
    const z = zipStore([
      { name: 'a.png', data: new Uint8Array([1, 2, 3]) },
      { name: 'ảnh.png', data: new Uint8Array([4]) },
    ]);
    const v = new DataView(z.buffer);
    expect(v.getUint32(0, true)).toBe(0x04034b50);
    expect(v.getUint32(z.length - 22, true)).toBe(0x06054b50);
    expect(v.getUint16(z.length - 22 + 10, true)).toBe(2);
    expect(parseValue('1.234,5')).toBe(1234.5);
    expect(parseValue('12.5')).toBe(12.5);
    expect(parseValue('')).toBeNull();
    expect(parseValue('abc')).toBeNull();
    expect(
      fromGrid({ categories: ['A'], names: ['S'], cells: [['3,5']] }).series[0]!.values,
    ).toEqual([3.5]);
  });
});

describe('BlueSlideEditor transitions, effects, charts and pictures', () => {
  it('sets a transition from the ribbon and edits effects in the pane', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chuyển trang' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Đẩy' }));
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'setTransition', transition: { kind: 'push' } }),
    );
    fireEvent.click(screen.getByText('Áp dụng cho mọi slide'));
    await waitFor(() =>
      expect(cmds()).toContainEqual(expect.objectContaining({ cmd: 'setTransition', all: true })),
    );
    // No tab opens the pane; its button does. It shows the slide's transition too.
    expect(screen.queryByTestId('anim-pane')).toBeNull();
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Hiệu ứng' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Ngăn hiệu ứng' }));
    await screen.findByTestId('anim-pane');
    await waitFor(() =>
      expect((screen.getByTestId('transition-kind') as HTMLSelectElement).value).toBe('push'),
    );

    // Select the title and add a fly-in, then edit its trigger and duration.
    const overlay = screen.getByTestId('slide-overlay');
    fireEvent.pointerDown(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(overlay, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    await screen.findByTestId('selection-box');
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Hiệu ứng' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Bay vào' }));
    await screen.findByTestId('anim-item-0');
    fireEvent.change(screen.getByTestId('anim-trigger-0'), { target: { value: 'afterPrevious' } });
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'setAnimation', index: 0, trigger: 'afterPrevious' }),
    );
    const dur = screen.getByTestId('anim-duration-0');
    fireEvent.change(dur, { target: { value: '1,5' } });
    fireEvent.blur(dur);
    await waitFor(() =>
      expect(cmds()).toContainEqual({ cmd: 'setAnimation', index: 0, durMs: 1500 }),
    );
    // Preview plays the slide in the pane.
    fireEvent.click(screen.getByTestId('anim-preview'));
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'show', slide: 0 }));
    expect(await screen.findAllByTestId('show-stage')).toHaveLength(1);
    fireEvent.click(screen.getByTestId('anim-remove-0'));
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'removeAnimation', index: 0 }));
  });

  it('plays click steps in the show before moving to the next slide', async () => {
    const { p, cmds, st } = fakePlatform();
    st.showAnims = true;
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    fireEvent.keyDown(window, { key: 'F5' });
    await screen.findByTestId('show-stage');
    // Layers and stage are checked together: the stage re-renders while the show loads.
    await waitFor(() => {
      expect(screen.getAllByTestId('show-layer')).toHaveLength(2);
      expect(screen.getByTestId('show-stage').dataset.slide).toBe('0');
    });
    // The animated title layer starts hidden (entrance on click 1).
    await waitFor(() =>
      expect(screen.getAllByTestId('show-layer')[1]!.dataset.visible).toBe('false'),
    );
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => expect(screen.getByTestId('show-stage').dataset.click).toBe('1'));
    await waitFor(() =>
      expect(screen.getAllByTestId('show-layer')[1]!.dataset.visible).toBe('true'),
    );
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => expect(screen.getByTestId('show-stage').dataset.slide).toBe('1'));
    await waitFor(() => expect(screen.getByTestId('show-stage').dataset.transition).toBe('push'));
    expect(cmds()).toContainEqual({ cmd: 'show', slide: 1 });
    // Back: the previous slide with its effects done.
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    await waitFor(() => expect(screen.getByTestId('show-stage').dataset.slide).toBe('0'));
    expect(screen.getByTestId('show-stage').dataset.click).toBe('1');
    fireEvent.keyDown(window, { key: 'Escape' });
    await screen.findByTestId('slide-overlay');
  });

  it('inserts a chart from the dialog and edits the selected chart', async () => {
    const { p, cmds, saved } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click(await screen.findByText('Biểu đồ'));
    await screen.findByTestId('chart-dialog');
    fireEvent.click(screen.getByTestId('chart-group-line'));
    fireEvent.click(screen.getByTestId('chart-ok'));
    await waitFor(() =>
      expect(cmds()).toContainEqual(expect.objectContaining({ cmd: 'insertChart', kind: 'line' })),
    );
    // Its data is edited once it is there.
    await screen.findByTestId('chart-data-dialog');
    fireEvent.change(screen.getByTestId('chart-title'), { target: { value: 'Doanh thu' } });
    fireEvent.change(screen.getByTestId('chart-cell-0-0'), { target: { value: '7,5' } });
    fireEvent.click(screen.getByTestId('chart-add-row'));
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    await waitFor(() =>
      expect(cmds()).toContainEqual(expect.objectContaining({ cmd: 'setChart', id: 7 })),
    );
    const ins = cmds().find((c) => c.cmd === 'setChart') as Extract<
      SlideCommand,
      { cmd: 'setChart' }
    >;
    // The grid shows the chart of the engine (here the fake one, which has that title already:
    // only what changed is sent), with the new row.
    expect(ins.title).toBeUndefined();
    expect(ins.data?.categories).toEqual(['Q1', 'Q2', '3']);
    expect(ins.data?.series[0]!.values[0]).toBe(7.5);
    expect(ins.data?.series[0]!.values[2]).toBeNull();
    // The chart tab edits the selected chart.
    fireEvent.mouseDown(await screen.findByRole('tab', { name: 'Thiết kế biểu đồ' }));
    fireEvent.click(await screen.findByText('Sửa dữ liệu'));
    await screen.findByTestId('chart-data-dialog');
    expect((screen.getByTestId('chart-title') as HTMLInputElement).value).toBe('Doanh thu');
    // Switch Row/Column and Refresh Data work on the open data window only.
    const cells = () =>
      ['chart.switchRowColumn', 'chart.refreshData'].map((id) =>
        document.querySelector(`button[data-command="${id}"]`)?.getAttribute('aria-disabled'),
      );
    await waitFor(() => expect(cells()).toEqual(['false', 'false']));
    fireEvent.change(screen.getByTestId('chart-legend'), { target: { value: 'none' } });
    // Ctrl+S from a cell saves with what the window holds, which OK does not send again.
    fireEvent.keyDown(screen.getByTestId('chart-cell-0-0'), { key: 's', ctrlKey: true });
    await waitFor(() => expect(saved).toHaveLength(1));
    const set = () => cmds().filter((c) => c.cmd === 'setChart');
    expect(set()).toHaveLength(2);
    expect(set()[1]).toMatchObject({ legend: 'none' });
    fireEvent.click(screen.getByTestId('chart-data-ok'));
    await waitFor(() => expect(cells()).toEqual(['true', 'true']));
    expect(set()).toHaveLength(2);
  });

  it('writes the cells of the open chart data window before the slide is left', async () => {
    const { p, cmds, saved } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click(await screen.findByText('Biểu đồ'));
    fireEvent.click(await screen.findByTestId('chart-ok'));
    await screen.findByTestId('chart-data-dialog');
    const type = (value: string) =>
      fireEvent.change(screen.getByTestId('chart-cell-0-0'), { target: { value } });
    const set = () => cmds().filter((c) => c.cmd === 'setChart');
    type('7,5');
    fireEvent.click(screen.getByTestId('thumb-2'));
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'goTo', slide: 1 }));
    expect(set()).toMatchObject([{ id: 7, data: { series: [{ values: [7.5, 2] }] } }]);
    const at = (cmd: string) => cmds().findLastIndex((c) => c.cmd === cmd);
    expect(at('setChart')).toBeLessThan(at('goTo'));
    expect(saved).toHaveLength(0);
  });

  it('saves as a show and plays with what the open chart data window holds', async () => {
    const { p, cmds, saved } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click(await screen.findByText('Biểu đồ'));
    fireEvent.click(await screen.findByTestId('chart-ok'));
    await screen.findByTestId('chart-data-dialog');
    const title = (value: string) =>
      fireEvent.change(screen.getByTestId('chart-title'), { target: { value } });
    const all = () => cmds().map((c) => (c.cmd === 'setChart' ? c.title : c.cmd));
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Ghi' }));
    title('Một');
    const show = document.querySelector('button[data-command="file.saveAsShow"]');
    fireEvent.click(show!);
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(all().indexOf('Một')).toBeGreaterThan(-1);
    expect(all().indexOf('Một')).toBeLessThan(all().indexOf('saveFormat'));
    title('Hai');
    fireEvent.keyDown(window, { key: 'F5' });
    await screen.findByTestId('show-stage');
    expect(all().indexOf('Hai')).toBeGreaterThan(-1);
    expect(all().indexOf('Hai')).toBeLessThan(all().lastIndexOf('show'));
  });

  it('offers chartex and volume stock charts in the chart dialog', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Chèn' }));
    fireEvent.click(await screen.findByText('Biểu đồ'));
    await screen.findByTestId('chart-dialog');
    fireEvent.click(screen.getByRole('radio', { name: 'Chứng khoán' }));
    screen.getByRole('radio', { name: 'Khối lượng–mở cửa–cao–thấp–đóng cửa' });
    // A category starts with its first kind.
    expect(screen.getByTestId('chart-kind').dataset.value).toBe('stock');
    expect(screen.getByTestId('chart-group-funnel')).toBeTruthy();
    fireEvent.click(screen.getByTestId('chart-group-waterfall'));
    fireEvent.click(screen.getByTestId('chart-ok'));
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({ cmd: 'insertChart', kind: 'waterfall' }),
      ),
    );
  });

  it('exports the current slide and all slides as PNG', async () => {
    const proto = HTMLCanvasElement.prototype as unknown as {
      getContext: unknown;
      toBlob: unknown;
    };
    const saveCtx = proto.getContext;
    const saveBlob = proto.toBlob;
    const ctx = new Proxy({}, { get: () => () => ({ addColorStop: () => {} }) });
    proto.getContext = () => ctx;
    proto.toBlob = (cb: (b: Blob) => void) =>
      cb(new Blob([new Uint8Array([137, 80, 78, 71])], { type: 'image/png' }));
    try {
      const { p, saved } = fakePlatform();
      render(<BlueSlideEditor platform={p} language="vi-VN" />);
      await openDeck(p);
      const exportPng = async () => {
        fireEvent.click(screen.getByTestId('file-tab'));
        const page = await screen.findByTestId('backstage');
        fireEvent.click(within(page).getByRole('button', { name: 'Xuất' }));
        const button = page.querySelector('[data-command="file.exportPng"]');
        fireEvent.click(button!);
      };
      await exportPng();
      await screen.findByTestId('export-png-dialog');
      fireEvent.click(screen.getByTestId('export-png-ok'));
      await waitFor(() => expect(saved).toContain('Báo cáo-1.png'));
      await exportPng();
      fireEvent.click(await screen.findByTestId('export-png-all'));
      fireEvent.change(screen.getByTestId('export-png-scale'), { target: { value: '1' } });
      fireEvent.click(screen.getByTestId('export-png-ok'));
      await waitFor(() => expect(saved).toContain('Báo cáo-png.zip'));
    } finally {
      proto.getContext = saveCtx;
      proto.toBlob = saveBlob;
    }
  });

  it('reorders slides by dragging in the slide sorter and plays slides in reading view', async () => {
    const { p, cmds, st } = fakePlatform();
    st.showAnims = true;
    render(<BlueSlideEditor platform={p} language="en-US" />);
    await openDeck(p, 'Open');
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'View' }));
    fireEvent.click(await screen.findByText('Slide Sorter'));
    const first = await screen.findByTestId('sorter-1');
    const third = screen.getByTestId('sorter-3');
    fireEvent.dragStart(first);
    fireEvent.dragOver(third);
    fireEvent.drop(third);
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'moveSlide', from: 0, to: 2 }));
    fireEvent.click(screen.getByText('Reading View'));
    await screen.findByTestId('reading-view');
    expect(screen.getByTestId('reading-status').textContent).toBe('Slide 1 of 3');
    // Slide 1 has one click step: the first "next" plays it, the second changes slide.
    await waitFor(() => expect(cmds()).toContainEqual({ cmd: 'show', slide: 0 }));
    fireEvent.click(screen.getByTestId('reading-next'));
    fireEvent.click(screen.getByTestId('reading-next'));
    await waitFor(() =>
      expect(screen.getByTestId('reading-status').textContent).toBe('Slide 2 of 3'),
    );
  });
});

describe('Draw tab (CORE-INK-001)', () => {
  it('draws a stroke with the pen as one addInk command', async () => {
    const { p, cmds } = fakePlatform();
    render(<BlueSlideEditor platform={p} language="vi-VN" />);
    await openDeck(p);
    fireEvent.mouseDown(screen.getByRole('tab', { name: 'Vẽ' }));
    fireEvent.click(await waitFor(() => document.querySelector('[data-pen="1"]')!));
    const layer = await screen.findByTestId('draw-layer');
    fireEvent.pointerDown(layer, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(layer, { clientX: 40, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(layer, { clientX: 40, clientY: 10, pointerId: 1 });
    await waitFor(() =>
      expect(cmds()).toContainEqual(
        expect.objectContaining({
          cmd: 'addInk',
          name: 'Nét mực',
          stroke: expect.objectContaining({ color: '1B1B1B', width: expect.closeTo(0.99, 2) }),
        }),
      ),
    );
    // Escape puts the pen down.
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByTestId('draw-layer')).toBeNull());
  });
});
