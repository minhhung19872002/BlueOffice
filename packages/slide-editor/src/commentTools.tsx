/**
 * Review › Comments: the thread that is chosen, Delete (one, those of the slide, of the deck),
 * Previous / Next through the whole deck, and Show Markup: a marker on the slide per thread.
 */
import type { CommandRegistry } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import type { SlideCommand, SlideEditResult, SlideThreadInfo } from '@blueoffice/platform';
import { MessageSquareText } from 'lucide-react';
import { useMemo, useState } from 'react';
import styles from './viewTools.module.css';

const KEY = 'bo.slide.showMarkup';

export interface CommentTools {
  /** Thread chosen in the pane, by its marker or with Next. */
  active: string | null;
  setActive: (id: string | null) => void;
  markup: boolean;
  setMarkup: (on: boolean) => void;
}

export function useCommentTools(): CommentTools {
  const [active, setActive] = useState<string | null>(null);
  const [markup, set] = useState(() => {
    try {
      return localStorage.getItem(KEY) !== '0';
    } catch {
      return true;
    }
  });
  return useMemo(
    () => ({
      active,
      setActive,
      markup,
      setMarkup: (on) => {
        set(on);
        try {
          localStorage.setItem(KEY, on ? '1' : '0');
        } catch {
          // Storage unavailable: the choice lasts for this session.
        }
      },
    }),
    [active, markup],
  );
}

type Place = { slide: number; id: string };

/**
 * The thread after (or before) the chosen one, round the end of the deck; without one the
 * nearest from the current slide on.
 */
export function stepComment(
  list: readonly Place[],
  at: { slide: number; id: string | null },
  back: boolean,
): Place | null {
  if (!list.length) return null;
  const n = list.length;
  const i = list.findIndex((p) => p.id === at.id && p.slide === at.slide);
  if (i >= 0) return list[(i + (back ? n - 1 : 1)) % n]!;
  if (back) return list.filter((p) => p.slide <= at.slide).pop() ?? list[n - 1]!;
  return list.find((p) => p.slide >= at.slide) ?? list[0]!;
}

/** The thread `Delete` takes: the chosen one, or the first of the slide. */
export function currentThread(
  threads: readonly SlideThreadInfo[] | undefined,
  active: string | null,
): string | null {
  const list = threads ?? [];
  return (list.find((t) => t.id === active) ?? list.find((t) => !t.legacy))?.id ?? null;
}

export interface CommentHost {
  /** The last answer of the engine. */
  last: () => SlideEditResult | null;
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null | undefined>;
  query: (cmd: SlideCommand) => Promise<SlideEditResult | null | undefined>;
  goTo: (slide: number) => void;
  openPane: () => void;
}

export function registerCommentTools<
  S extends { hasDeck: boolean; hasComments?: boolean; deckComments?: boolean },
>(reg: CommandRegistry<S>, tools: CommentTools, host: CommentHost): () => void {
  const deck = (s: S) => s.hasDeck;
  const here = (s: S) => s.hasDeck && !!s.hasComments;
  const any = (s: S) => s.hasDeck && !!s.deckComments;
  const step = (back: boolean) => async () => {
    const list = (await host.query({ cmd: 'commentList' }))?.commentList ?? [];
    const slide = host.last()?.slide ?? 0;
    const to = stepComment(list, { slide, id: tools.active }, back);
    host.openPane();
    if (!to) return;
    if (to.slide !== slide) host.goTo(to.slide);
    tools.setActive(to.id);
  };
  const off = [
    reg.register({
      id: 'review.deleteComment',
      isEnabled: here,
      run: async () => {
        const id = currentThread(host.last()?.comments, tools.active);
        if (!id) return;
        await host.run({ cmd: 'deleteComment', id });
        tools.setActive(null);
      },
    }),
    reg.register({
      id: 'review.deleteSlideComments',
      isEnabled: here,
      run: async () => {
        await host.run({ cmd: 'deleteComments' });
        tools.setActive(null);
      },
    }),
    reg.register({
      id: 'review.deleteAllComments',
      isEnabled: any,
      run: async () => {
        await host.run({ cmd: 'deleteComments', deck: true });
        tools.setActive(null);
      },
    }),
    reg.register({ id: 'review.previousComment', isEnabled: any, run: step(true) }),
    reg.register({ id: 'review.nextComment', isEnabled: any, run: step(false) }),
    reg.register({
      id: 'review.showMarkup',
      isEnabled: deck,
      isChecked: () => tools.markup,
      run: async () => tools.setMarkup(!tools.markup),
    }),
  ];
  return () => off.forEach((f) => f());
}

/** One marker per thread: where the file puts it, else at its object, else down the left edge. */
export function CommentMarkers({
  threads,
  edit,
  scale,
  active,
  onPick,
}: {
  threads: readonly SlideThreadInfo[];
  edit: SlideEditResult | null;
  /** Pixels per point. */
  scale: number;
  active: string | null;
  onPick: (id: string) => void;
}) {
  const { t } = useTranslation();
  let free = 0;
  return (
    <>
      {threads.map((th) => {
        const shape = edit?.selection.find((s) => s.id === th.shape);
        const at =
          th.pos ??
          (shape
            ? ([shape.rect.cx + shape.rect.w / 2, shape.rect.cy - shape.rect.h / 2] as const)
            : ([4, 4 + free++ * 30] as const));
        const first = th.comments[0];
        const label = t('slideView.marker', {
          author: first?.author ?? '',
          text: first?.text ?? '',
        });
        return (
          <button
            key={th.id}
            type="button"
            className={styles.marker}
            style={{ left: Math.max(0, at[0] * scale), top: Math.max(0, at[1] * scale) }}
            aria-label={label}
            title={label}
            aria-pressed={active === th.id}
            data-done={th.done || undefined}
            data-testid="comment-marker"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => onPick(th.id)}
          >
            <MessageSquareText size={14} aria-hidden="true" />
          </button>
        );
      })}
    </>
  );
}
