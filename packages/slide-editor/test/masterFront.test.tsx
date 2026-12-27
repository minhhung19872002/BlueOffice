// @vitest-environment happy-dom
import { Ribbon } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import { tabsOfMaster, useMasterTabInFront } from '../src/masterFront';

afterEach(cleanup);

const plain = ['home', 'view'].map((id) => ({ id, label: id, groups: [] }));

function Editor({ master }: { master: string | null }) {
  const [tab, setTab] = useState('home');
  useMasterTabInFront(master, tab, setTab);
  return (
    <Ribbon
      tabs={[...(master ? [{ id: master, label: master, groups: [] }] : []), ...plain]}
      value={tab}
      onValueChange={setTab}
    />
  );
}

const inFront = () => screen.getByRole('tab', { selected: true }).textContent;
const pick = (name: string) =>
  fireEvent.mouseDown(screen.getByRole('tab', { name }), { button: 0 });

describe('the tab of a master view', () => {
  it.each(['slideMaster', 'pageMaster'])('%s comes to the front and goes to Home', (master) => {
    const { rerender } = render(<Editor master={null} />);
    pick('view');
    expect(inFront()).toBe('view');
    rerender(<Editor master={master} />);
    expect(inFront()).toBe(master);
    rerender(<Editor master={null} />);
    expect(inFront()).toBe('home');
  });

  it('leaves the tab picked in the master view, and comes to the front again the next time', () => {
    const { rerender } = render(<Editor master={null} />);
    pick('view');
    rerender(<Editor master="slideMaster" />);
    pick('view');
    rerender(<Editor master="slideMaster" />);
    expect(inFront()).toBe('view');
    rerender(<Editor master={null} />);
    expect(inFront()).toBe('view');
    rerender(<Editor master="slideMaster" />);
    expect(inFront()).toBe('slideMaster');
  });
});

describe('the tabs of a master view', () => {
  const button = (id: string) => ({ id, label: id, onSelect: () => undefined });
  const tab = (id: string, ...groups: { id: string; items: string[] }[]) => ({
    id,
    label: id,
    groups: groups.map((g) => ({ id: g.id, label: g.id, items: g.items.map(button) })),
  });
  const ids = (tabs: { id: string }[]) => tabs.map((x) => x.id);
  const rest = [
    'home',
    'insert',
    'draw',
    'design',
    'transitions',
    'animations',
    'slideShow',
    'record',
    'review',
    'view',
  ].map((id) =>
    id === 'design'
      ? tab(id, { id: 'g', items: ['design.themes', 'design.colorsMenu', 'design.slideSize'] })
      : tab(id),
  );
  const slideMaster = tab(
    'slideMaster',
    { id: 'masterLayout', items: [] },
    { id: 'masterBackground', items: [] },
  );

  // Which tabs stay was read from the reference on 2026-12-27.
  it('slide master: no Design, Slide Show and Record; its own tab has the theme', () => {
    const tabs = tabsOfMaster([slideMaster, ...rest], 'slideMaster', 'Themes');
    expect(ids(tabs)).toEqual([
      'slideMaster',
      'home',
      'insert',
      'draw',
      'transitions',
      'animations',
      'review',
      'view',
    ]);
    const groups = tabs[0]!.groups;
    expect(ids(groups)).toEqual(['masterLayout', 'masterTheme', 'masterBackground']);
    expect(ids(groups[1]!.items)).toEqual(['design.themes']);
    // Its colours, fonts and effects are small buttons beside the background's.
    expect(ids(groups[2]!.items)).toEqual(['design.colorsMenu']);
    expect(groups[2]!.items[0]!.size).toBe('small');
  });

  it('handout and notes master: no transitions and animations either', () => {
    const tabs = tabsOfMaster([tab('pageMaster'), ...rest], 'pageMaster', 'Themes');
    expect(ids(tabs)).toEqual(['pageMaster', 'home', 'insert', 'draw', 'review', 'view']);
  });

  it('other views keep every tab', () => {
    expect(tabsOfMaster(rest, null, 'Themes')).toBe(rest);
  });
});
