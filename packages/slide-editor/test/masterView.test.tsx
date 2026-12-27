// @vitest-environment happy-dom
import { CommandRegistry } from '@blueoffice/editor';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideCommand, SlideDesignInfo, SlideEditResult } from '@blueoffice/platform';
import { Ribbon } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  RenameDialog,
  masterState,
  registerDesignChoices,
  registerMasterCommands,
  toBase64,
  type MasterState,
} from '../src/masterView';
import { MasterLayoutDialog, masterTab } from '../src/masterTab';
import { designTab, stacked } from '../src/ribbonTabs';

afterEach(cleanup);

const i18n = createI18n('vi-VN');
const t = i18n.t.bind(i18n) as (key: string, o?: Record<string, unknown>) => string;

const design: SlideDesignInfo = {
  cx: 12_192_000,
  cy: 6_858_000,
  sizeKind: null,
  theme: 'BlueSlide',
  colors: 'BlueSlide',
  fonts: 'BlueSlide',
  masters: [
    {
      index: 0,
      name: '',
      theme: 'BlueSlide',
      layouts: [
        { index: 0, name: 'Title Slide' },
        { index: 1, name: 'Title and Content' },
      ],
    },
  ],
  themes: [{ id: 'harbor', colors: ['14324F', 'E8EEF4', '1B6CA8'], fonts: ['Carlito', 'Carlito'] }],
  backgroundStyles: [
    {
      id: 1,
      text: '44546A',
      fill: { kind: 'solid', color: { rgb: 'FFFFFF', transparency: 0 } },
    },
  ],
  colorVariants: [{ id: 'bamboo', colors: ['1E3B2A'], fonts: null }],
  fontVariants: [{ id: 'tinos', colors: [], fonts: ['Tinos', 'Liberation Sans'] }],
};

function viewResult(slide: number): SlideEditResult {
  return {
    slide,
    masterView: {
      items: [
        {
          kind: 'master',
          name: 'Chính',
          master: 0,
          uses: 2,
          preserved: true,
          hideGraphics: false,
          title: true,
          footers: false,
        },
        {
          kind: 'layout',
          name: 'Trống',
          master: 0,
          uses: 0,
          preserved: false,
          hideGraphics: true,
          title: false,
          footers: true,
        },
      ],
    },
  } as unknown as SlideEditResult;
}

describe('BlueSlide master view helpers', () => {
  it('encodes theme files as base64', () => {
    // RFC 4648 §4: 00 01 02 FF → "AAEC/w==".
    expect(toBase64(new Uint8Array([0, 1, 2, 255]))).toBe('AAEC/w==');
  });

  it('reads the current view slide', () => {
    expect(masterState(null)).toEqual({ masterView: false });
    expect(masterState(viewResult(0))).toMatchObject({
      masterView: true,
      masterItem: 'master',
      preserved: true,
      layoutTitle: true,
    });
    expect(masterState(viewResult(1))).toMatchObject({
      masterItem: 'layout',
      hideGraphics: true,
      preserved: true,
      layoutFooters: true,
    });
  });
});

describe('BlueSlide master commands', () => {
  function setup() {
    const sent: SlideCommand[] = [];
    const reg = new CommandRegistry<MasterState>();
    const openSize = vi.fn();
    const openRename = vi.fn();
    const openElements = vi.fn();
    const bytes = new Uint8Array([1, 2, 3]);
    registerMasterCommands(reg, {
      run: (c) => sent.push(c),
      openSize,
      openRename,
      openElements,
      pickThemeFile: async () => bytes,
      names: () => ({ layout: 'Bố cục của tôi', master: 'Trang cái mới' }),
    });
    registerDesignChoices(reg, (c) => sent.push(c), design);
    return { sent, reg, openSize, openRename };
  }

  it('maps registry commands onto engine commands', async () => {
    const { sent, reg, openSize, openRename } = setup();
    const normal: MasterState = { hasDeck: true, masterView: false };
    const layout: MasterState = { hasDeck: true, masterView: true, masterItem: 'layout' };
    const master: MasterState = { hasDeck: true, masterView: true, masterItem: 'master' };
    expect(reg.isEnabled('view.slideMaster', normal)).toBe(true);
    expect(reg.isEnabled('master.insertLayout', normal)).toBe(false);
    expect(reg.isEnabled('master.placeholder.picture', master)).toBe(false);
    expect(reg.isEnabled('master.placeholder.picture', layout)).toBe(true);
    // The Slide Master tab has a Size group of its own.
    expect(reg.isEnabled('design.slideSize', layout)).toBe(true);
    expect(reg.isEnabled('master.elements', layout)).toBe(false);
    expect(reg.isEnabled('master.elements', master)).toBe(true);
    await reg.execute('view.slideMaster', normal);
    await reg.execute('master.insertLayout', layout);
    await reg.execute('master.insertMaster', master);
    await reg.execute('master.placeholder.picture', layout);
    await reg.execute('master.footers.off', layout);
    await reg.execute('design.hideGraphics.on', normal);
    await reg.execute('design.theme.harbor', normal);
    await reg.execute('design.colors.bamboo', normal);
    await reg.execute('design.fonts.tinos', normal);
    await reg.execute('design.themeFile', normal);
    await reg.execute('master.close', layout);
    await reg.execute('design.slideSize', normal);
    await reg.execute('design.size.standard', normal);
    await reg.execute('master.rename', layout);
    expect(openSize.mock.calls).toEqual([[], ['standard']]);
    expect(openRename).toHaveBeenCalledOnce();
    expect(sent).toEqual([
      { cmd: 'masterView', on: true },
      { cmd: 'insertLayout', name: 'Bố cục của tôi' },
      { cmd: 'addMaster', name: 'Trang cái mới' },
      { cmd: 'insertPlaceholder', kind: 'picture' },
      { cmd: 'layoutElements', footers: false },
      { cmd: 'hideBackgroundGraphics', hide: true },
      { cmd: 'applyTheme', builtin: 'harbor' },
      { cmd: 'themeVariant', colors: 'bamboo' },
      { cmd: 'themeVariant', fonts: 'tinos' },
      { cmd: 'applyTheme', file: 'AQID' },
      { cmd: 'masterView', on: false },
    ]);
  });

  it('builds the Slide master and Design tabs', () => {
    const { reg, sent } = setup();
    const state: MasterState = { hasDeck: true, masterView: true, masterItem: 'layout' };
    const item = (
      id: string,
      label: string,
      icon: React.ReactNode,
      size: 'large' | 'small' = 'large',
      checked?: boolean,
    ) => ({
      id,
      label,
      icon,
      size,
      enabled: reg.isEnabled(id, state),
      checked,
      onSelect: () => void reg.execute(id, state),
    });
    const run = (c: SlideCommand) => sent.push(c);
    const context = {
      t,
      item,
      state: { hasDeck: true, masterView: false, hasText: false, hasSelection: false },
      edit: { design } as SlideEditResult,
      run,
      exec: () => undefined,
      slides: [3],
    };
    const tabs = [stacked(masterTab(context, state)), designTab(context)];
    expect(tabs[0]!.groups.map((g) => g.items.map((i) => i.id))).toEqual([
      [
        'master.insertMaster',
        'master.insertLayout',
        'master.delete',
        'master.rename',
        'master.preserve.on',
      ],
      ['master.elements', 'master.placeholderMenu', 'master.title.on', 'master.footers.on'],
      ['master.backgroundMenu', 'design.hideGraphics.on'],
      ['design.slideSizeMenu'],
      ['master.close'],
    ]);
    const [box, insert, title] = tabs[0]!.groups[1]!.items;
    // Placeholders go into a layout; the box is the master's.
    expect(box!.enabled).toBe(false);
    expect(insert!.menu).toHaveLength(8);
    expect(insert!.enabled).toBe(true);
    expect(title!.checkbox).toBe(true);
    render(
      <I18nextProvider i18n={i18n}>
        <Ribbon tabs={tabs} value="design" />
      </I18nextProvider>,
    );
    expect(tabs[0]!.label).toBe('Trang chiếu cái');
    expect(tabs[1]!.groups.map((g) => g.id)).toEqual([
      'designThemes',
      'designCustomize',
      'designSlides',
      'designIdeas',
    ]);
    expect(tabs[1]!.groups[0]!.items[0]!.menu![0]!.label).toBe('Bến cảng');
    expect(screen.getByRole('button', { name: 'Bến cảng' })).toBeTruthy();
    // Design suggestions (CORE-DESIGN-001) open their pane through the command registry.
    expect(tabs[1]!.groups[3]!.items[0]!.id).toBe('design.ideas');
    // Applying a layout to the current slide.
    fireEvent.click(screen.getByTestId('slide.layout-menu'));
    fireEvent.click(document.querySelector('[data-command="design.layout.1"]')!);
    fireEvent.click(screen.getByTestId('design.backgroundMenu-menu'));
    fireEvent.click(document.querySelector('[data-style="1"]')!);
    expect(sent[0]).toEqual({ cmd: 'applyLayout', layout: 1, slides: [3] });
    expect(sent).toContainEqual({ cmd: 'setBackgroundStyle', style: 1 });
  });
});

describe('BlueSlide slide size and rename dialogs', () => {
  it('brings placeholders of the master back, those it has stay', () => {
    const onApply = vi.fn();
    const has = { title: true, body: true, date: false, footer: false, number: false };
    render(
      <I18nextProvider i18n={i18n}>
        <MasterLayoutDialog has={has} onClose={() => {}} onApply={onApply} />
      </I18nextProvider>,
    );
    expect(screen.getByTestId('master-element-title')).toHaveProperty('disabled', true);
    fireEvent.click(screen.getByTestId('master-element-date'));
    fireEvent.click(screen.getByTestId('master-layout-ok'));
    expect(onApply).toHaveBeenCalledWith({ cmd: 'masterElements', ...has, date: true });
  });

  it('renames the current master or layout', () => {
    const onRename = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <RenameDialog open initial="Trống" onClose={() => {}} onRename={onRename} />
      </I18nextProvider>,
    );
    const input = screen.getByTestId('master-rename-input') as HTMLInputElement;
    expect(input.value).toBe('Trống');
    fireEvent.change(input, { target: { value: '  ' } });
    expect((screen.getByTestId('master-rename-ok') as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(input, { target: { value: ' Ảnh lớn ' } });
    fireEvent.click(screen.getByTestId('master-rename-ok'));
    expect(onRename).toHaveBeenCalledWith('Ảnh lớn');
  });
});
