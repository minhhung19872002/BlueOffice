// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { Platform, SlideMediaInfo, SlideShowInfo } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AudienceLink, type AudienceTools } from '../src/audience';
import { AudienceView } from '../src/AudienceView';
import { BrowseScrollbar } from '../src/browseShow';

afterEach(cleanup);

/** Message channels of one process: what one end posts, the others get. */
function channels() {
  const all = new Map<string, Set<(m: unknown) => void>>();
  return (id: string) => {
    const peers = all.get(id) ?? new Set();
    all.set(id, peers);
    const mine = new Set<(m: unknown) => void>();
    return {
      post: (m: unknown) => {
        const copy: unknown = JSON.parse(JSON.stringify(m));
        for (const f of [...peers]) if (!mine.has(f)) f(copy);
      },
      onMessage: (f: (m: unknown) => void) => {
        mine.add(f);
        peers.add(f);
        return () => {
          mine.delete(f);
          peers.delete(f);
        };
      },
      close: () => {
        for (const f of mine) peers.delete(f);
      },
    };
  };
}

const narration: SlideMediaInfo = {
  id: 9,
  name: 'Narration 9',
  kind: 'audio',
  rect: [900, 500, 32, 32],
  part: '/ppt/media/media1.wav',
  link: null,
  mime: 'audio/wav',
  recorded: 'narration',
} as unknown as SlideMediaInfo;

/** What the audience screens asked the engine. */
const commands: { cmd: string; slide: number }[] = [];
afterEach(() => void (commands.length = 0));

/** An audience screen on a deck of three slides whose slides carry a narration. */
function audience(channel: ReturnType<typeof channels>, opening: Promise<void>) {
  const pages = [0, 1, 2].map(() => ({ width: 960, height: 540 }));
  const show = (slide: number): SlideShowInfo => ({
    slide,
    width: 960,
    height: 540,
    transition: null,
    layers: [{ ids: [1], backdrop: true, page: { width: 960, height: 540, commands: [] } }],
    animations: [],
    clicks: 0,
    media: [narration],
    links: [
      {
        shapeId: 4,
        rect: [96, 54, 96, 54],
        action: { kind: 'url', url: 'https://example.vn/' },
        highlight: true,
        text: true,
        key: 'https://example.vn/',
      },
    ],
  });
  const engine = {
    init: vi.fn(async () => {}),
    open: vi.fn(async () => {
      await opening;
      return { name: 'a.pptx', pageCount: 3, pages, wordCount: 0, kind: 'slide' };
    }),
    slideCommand: vi.fn(async (c: { cmd: string; slide: number }) => {
      commands.push(c);
      return { show: show(c.slide) };
    }),
    getMedia: vi.fn(async () => new Uint8Array([1])),
    getPage: vi.fn(async () => pages[0]),
  };
  return { engine, window: { setTitle: () => {} }, channel } as unknown as Platform;
}

const tools = (more: Partial<AudienceTools> = {}): AudienceTools => ({
  white: false,
  zoom: { scale: 1, x: 0, y: 0 },
  ink: [
    {
      points: [
        [10, 10],
        [50, 40],
      ],
      color: 'D7261E',
      width: 2,
    },
  ],
  ...more,
});

async function open(opening: Promise<void> = Promise.resolve()) {
  const channel = channels();
  let id = '';
  const presenter = {
    channel,
    window: {
      openNew: async (u: string) => {
        id = decodeURIComponent(u.split('audience=')[1]!);
      },
    },
  } as unknown as Platform;
  const link = new AudienceLink(presenter, async () => ({
    name: 'a.pptx',
    bytes: new Uint8Array([80, 75]),
  }));
  await link.start(0);
  const show = () =>
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <AudienceView platform={audience(channel, opening)} channel={id} />
      </I18nextProvider>,
    );
  return { link, show };
}

describe('the audience screen follows the presenter', () => {
  it('shows the ink drawn before the screen opened, at the step reached', async () => {
    const { link, show } = await open();
    link.update(1, false, false, 2, 'click', tools());
    show();
    const stage = await screen.findByTestId('show-stage');
    await waitFor(() => expect(stage.dataset.slide).toBe('1'));
    expect(stage.dataset.click).toBe('2');
    expect(screen.getByTestId('show-ink').dataset.strokes).toBe('1');
    link.stop();
  });

  it('keeps what the presenter did while the deck was opening', async () => {
    let done = () => {};
    const { link, show } = await open(new Promise((r) => (done = r)));
    show();
    await act(async () => {});
    link.update(2, false, false, 1, 'click', tools());
    await act(async () => done());
    const stage = await screen.findByTestId('show-stage');
    await waitFor(() => expect(stage.dataset.slide).toBe('2'));
    expect(stage.dataset.click).toBe('1');
    expect(screen.getByTestId('show-ink').dataset.strokes).toBe('1');
    link.stop();
  });

  it('draws a stroke while the presenter draws it', async () => {
    const { link, show } = await open();
    show();
    await screen.findByTestId('show-stage');
    const stroke = tools().ink[0]!;
    act(() => link.update(0, false, false, 0, 'jump', tools({ ink: [] })));
    await waitFor(() => expect(screen.getByTestId('show-ink').dataset.strokes).toBe('0'));
    act(() => link.update(0, false, false, 0, 'jump', tools()));
    await waitFor(() => expect(screen.getByTestId('show-ink').dataset.strokes).toBe('1'));
    const longer = { ...stroke, points: [...stroke.points, [90, 20] as [number, number]] };
    act(() => link.update(0, false, false, 0, 'jump', tools({ ink: [longer] })));
    await waitFor(() =>
      expect(screen.getByTestId('show-ink').querySelector('path')?.getAttribute('d')).toContain(
        'L90 20',
      ),
    );
    link.stop();
  });

  it('leaves narrations out when the show setup turns them off', async () => {
    const { link, show } = await open();
    link.update(0, false, false, 0, 'jump', tools({ narration: true }));
    show();
    await screen.findByTestId('media-audio');
    act(() => link.update(0, false, false, 0, 'jump', tools({ narration: false })));
    await waitFor(() => expect(screen.queryByTestId('media-audio')).toBeNull());
    link.stop();
  });

  it('plays a slide without its earlier recording while it is recorded again', async () => {
    const { link, show } = await open();
    link.update(1, false, false, 0, 'jump', tools({ recording: true }));
    show();
    const stage = await screen.findByTestId('show-stage');
    await waitFor(() => expect(stage.dataset.slide).toBe('1'));
    const asked = () => commands.filter((c) => c.slide === 1).map((c) => c.cmd);
    await waitFor(() => expect(asked()).toContain('recordingShow'));
    // The recording is over: the slide plays as it is saved again.
    commands.length = 0;
    act(() => link.update(1, false, false, 0, 'jump', tools()));
    await waitFor(() => expect(asked()).toContain('show'));
    expect(asked()).not.toContain('recordingShow');
    link.stop();
  });

  it('sees the flash of an action and the colour of followed links', async () => {
    const { link, show } = await open();
    const key = 'https://example.vn/';
    link.update(1, false, false, 0, 'jump', tools({ links: { followed: [] } }));
    show();
    const stage = await screen.findByTestId('show-stage');
    await waitFor(() => expect(stage.dataset.slide).toBe('1'));
    await waitFor(() => expect(commands.some((c) => c.cmd === 'show' && c.slide === 1)).toBe(true));
    await act(async () => {});
    expect(screen.queryByTestId('audience-link-flash')).toBeNull();
    const hit = { slide: 1, id: '4', on: 'click' as const, n: 1 };
    act(() => link.update(1, false, false, 0, 'jump', tools({ links: { followed: [key], hit } })));
    expect(await screen.findByTestId('audience-link-flash')).toBeTruthy();
    await waitFor(() => expect(commands).toContainEqual({ cmd: 'actionFollowed', key }));
    // It is short, and the same action told again (ink, zoom) does not flash again.
    await waitFor(() => expect(screen.queryByTestId('audience-link-flash')).toBeNull());
    const told = commands.filter((c) => c.cmd === 'actionFollowed').length;
    act(() => link.update(1, false, false, 0, 'jump', tools({ links: { followed: [key], hit } })));
    await act(async () => {});
    expect(screen.queryByTestId('audience-link-flash')).toBeNull();
    expect(commands.filter((c) => c.cmd === 'actionFollowed')).toHaveLength(told);
    // The show starts again: no link is followed.
    act(() => link.update(1, false, false, 0, 'jump', tools({ links: { followed: [] } })));
    await waitFor(() => expect(commands).toContainEqual({ cmd: 'actionResetFollowed' }));
    link.stop();
  });

  it('is told to stay silent beside the presenter, not on a presentation display', async () => {
    const sent: { type: string; tools?: AudienceTools }[] = [];
    const bus = { post: (m: never) => void sent.push(m), onMessage: () => () => {}, close() {} };
    const p = {
      channel: () => bus,
      window: { openNew: async () => {} },
      displays: { open: async () => bus },
    } as unknown as Platform;
    const link = new AudienceLink(p, async () => ({ name: 'a', bytes: new Uint8Array() }));
    await link.start(0, { kind: 'window' });
    link.update(0, false, false, 0, 'jump', tools());
    await link.start(0, { kind: 'presentation' });
    link.update(0, false, false, 0, 'jump', tools());
    expect(sent.map((m) => m.tools?.silent)).toEqual([true, false]);
  });
});

describe('the scroll bar of a browsed show', () => {
  const labels = { previous: 'Previous', next: 'Next' };

  it('moves through the playing order without clicking the slide', () => {
    const go = vi.fn();
    const slide = vi.fn();
    render(
      <div onClick={slide}>
        <BrowseScrollbar at={1} count={3} onGo={go} labels={labels} />
      </div>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    fireEvent.click(screen.getByRole('button', { name: 'Previous' }));
    expect(go.mock.calls).toEqual([[2], [0]]);
    expect(slide).not.toHaveBeenCalled();
  });

  it('rests on the last slide at the end screen', () => {
    render(<BrowseScrollbar at={3} count={3} onGo={() => {}} labels={labels} />);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Next' }).disabled).toBe(true);
  });
});
