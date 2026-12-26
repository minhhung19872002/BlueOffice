import type { SlideActionInfo, SlideActionOut } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { linkOf, openLink, slideMenuSpec } from '../src/linkMenu';

/** SLIDE-ACTION-001: the link lines of the context menus and "Open link". */

const link = (
  target: SlideActionOut['target'],
  safety: SlideActionOut['safety'] = 'internal',
): SlideActionOut => ({ target, safety, highlight: false, locked: false }) as SlideActionOut;
const info = (click: SlideActionOut | null): SlideActionInfo => ({
  scope: 'shape',
  click,
  hover: null,
  text: '',
  slides: [],
});
const lines = (i: SlideActionInfo | null) =>
  slideMenuSpec('shape', i, 1, 3).filter((id) => id.includes('link'));

describe('link lines of the context menus', () => {
  it('open and remove are there only on a link', () => {
    expect(lines(null)).toEqual(['insert.link']);
    expect(lines(info(null))).toEqual(['insert.link']);
    // A sound or highlight without a target is not a link.
    expect(lines(info(link({ kind: 'none' })))).toEqual(['insert.link']);
    expect(lines(info(link({ kind: 'slide', slide: 2 })))).toEqual([
      'insert.link',
      'link.open',
      'link.remove',
    ]);
  });

  it('a link that leads nowhere outside a show can only be removed', () => {
    expect(lines(info(link({ kind: 'lastViewed' })))).toEqual(['insert.link', 'link.remove']);
    expect(linkOf(info({ ...link({ kind: 'next' }), locked: true }))).toBeNull();
  });
});

describe('open link', () => {
  it('jumps go to their slide, inside the deck only', () => {
    const go = (t: SlideActionOut['target'], at = 1) => openLink(link(t), at, 3);
    expect(go({ kind: 'slide', slide: 2 })).toEqual({ kind: 'goTo', slide: 2 });
    expect(go({ kind: 'first' })).toEqual({ kind: 'goTo', slide: 0 });
    expect(go({ kind: 'last' })).toEqual({ kind: 'goTo', slide: 2 });
    expect(go({ kind: 'next' })).toEqual({ kind: 'goTo', slide: 2 });
    expect(go({ kind: 'prev' })).toEqual({ kind: 'goTo', slide: 0 });
    expect(go({ kind: 'next' }, 2)).toBeNull();
    expect(go({ kind: 'slide', slide: 9 })).toBeNull();
  });

  it('web and mail addresses are asked about, everything else is refused', () => {
    const url = (u: string) => openLink(link({ kind: 'url', url: u }, 'external'), 0, 3);
    expect(url('https://example.vn/')).toMatchObject({ kind: 'external', mail: false });
    expect(url('mailto:a@example.vn')).toMatchObject({ kind: 'external', mail: true });
    expect(url('javascript:alert(1)')).toMatchObject({ kind: 'blocked', reason: 'scheme' });
    expect(openLink(link({ kind: 'program', path: 'calc.exe' }, 'blocked'), 0, 3)).toMatchObject({
      kind: 'blocked',
      reason: 'program',
    });
  });
});
