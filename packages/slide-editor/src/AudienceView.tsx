import { GlyphStore, ImageStore } from '@blueoffice/canvas-host';
import { useTranslation } from '@blueoffice/i18n';
import type { DocInfo, EngineHost, Platform } from '@blueoffice/platform';
import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { fromBase64, isAudienceMsg, type AudienceMsg, type AudienceTools } from './audience';
import { InkStrokes, zoomCss } from './showTools';
import toolStyles from './showTools.module.css';
import type { ShowPos } from './player';
import { fit } from './show';
import { LinkEcho, useFollowedLinks } from './showLinks';
import { ShowCache, ShowStage } from './ShowStage';
import styles from './SlideEditor.module.css';

export interface AudienceViewProps {
  platform: Platform;
  /** Channel id given by the presenter window. */
  channel: string;
}

/**
 * Audience screen of the presenter view (second window / screen): only the
 * current slide, following the presenter (slide, black screen, end).
 */
export function AudienceView({ platform, channel }: AudienceViewProps) {
  const { t } = useTranslation();
  const engine = platform.engine;
  const glyphs = useMemo(() => new GlyphStore(engine), [engine]);
  const images = useMemo(() => new ImageStore(engine), [engine]);
  // Closing the editor releases the decoded pictures (CORE-PERF-001).
  useEffect(() => () => images.clear(), [images]);
  const [info, setInfo] = useState<DocInfo | null>(null);
  const [show, setShow] = useState({ slide: 0, black: false, ended: false });
  const [tools, setTools] = useState<AudienceTools | null>(null);
  // While the show is recorded, a slide plays without its earlier recording.
  const recording = tools?.recording ?? false;
  const cache = useMemo(() => new ShowCache(engine, '', recording), [engine, recording]);
  const [pos, setPos] = useState<ShowPos & { from: number | null }>({
    slide: 0,
    click: 0,
    enter: 'jump',
    from: null,
  });
  const [size, setSize] = useState({ width: window.innerWidth, height: window.innerHeight });

  useEffect(() => {
    platform.window.setTitle(t('slideEditor.audienceTitle'));
    const onResize = () => setSize({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [platform, t]);

  useEffect(() => {
    const bus = platform.channel?.(channel);
    if (!bus) return;
    let loaded = false;
    let cancelled = false;
    let opened = false;
    // The newest state that came while the deck was opening.
    let waiting: Extract<AudienceMsg, { type: 'show' }> | null = null;
    const follow = (msg: Extract<AudienceMsg, { type: 'show' }>) => {
      setShow({ slide: msg.slide, black: msg.black, ended: msg.ended });
      setTools(msg.tools ?? null);
      setPos((p) => ({
        slide: msg.slide,
        click: msg.click ?? 0,
        enter: msg.enter ?? 'jump',
        from: msg.enter === 'transition' && p.slide !== msg.slide ? p.slide : null,
        ...(msg.zoom ? { zoom: msg.zoom } : {}),
      }));
    };
    const off = bus.onMessage((m) => {
      if (!isAudienceMsg(m)) return;
      const msg: AudienceMsg = m;
      if (msg.type === 'deck' && !loaded) {
        loaded = true;
        void (async () => {
          await engine.init();
          const doc = await engine.open(fromBase64(msg.data), msg.name);
          if (cancelled) return;
          setInfo(doc);
          setShow({ slide: msg.slide, black: msg.black, ended: false });
          setPos({ slide: msg.slide, click: 0, enter: 'jump', from: null });
          opened = true;
          if (waiting) follow(waiting);
        })();
      } else if (msg.type === 'show') {
        if (opened) follow(msg);
        else waiting = msg;
      }
    });
    // Ask until the presenter answers (it may still be setting up).
    bus.post({ type: 'hello' } satisfies AudienceMsg);
    const timer = setInterval(() => {
      if (loaded) clearInterval(timer);
      else bus.post({ type: 'hello' } satisfies AudienceMsg);
    }, 700);
    return () => {
      cancelled = true;
      clearInterval(timer);
      off();
      bus.close();
    };
  }, [platform, channel, engine]);

  return (
    <AudienceScreen
      engine={engine}
      glyphs={glyphs}
      images={images}
      cache={cache}
      info={info}
      show={show}
      tools={tools}
      pos={pos}
      size={size}
      testId="audience-view"
    />
  );
}

export interface AudienceScreenProps {
  engine: EngineHost;
  glyphs: GlyphStore;
  images: ImageStore;
  cache: ShowCache;
  /** The deck once opened. */
  info: DocInfo | null;
  show: { slide: number; black: boolean; ended: boolean };
  tools: AudienceTools | null;
  pos: ShowPos & { from: number | null };
  size: { width: number; height: number };
  /** Shown instead of the slide (the presenter has not started yet). */
  waiting?: string | null;
  testId: string;
  /** Over the slide (captions of an online presentation). */
  children?: ReactNode;
}

/** The followed slide (audience screen, online presentation viewers). */
export function AudienceScreen({
  engine,
  glyphs,
  images,
  cache,
  info,
  show,
  tools,
  pos,
  size,
  waiting,
  testId,
  children,
}: AudienceScreenProps) {
  const { t } = useTranslation();
  useFollowedLinks(engine, cache, info ? tools : null);
  const count = info?.pageCount ?? 0;
  const page = info?.pages[Math.min(show.slide, Math.max(0, count - 1))] ?? {
    width: 960,
    height: 540,
  };
  const box = fit(page, size);
  const visible = info && !waiting && !show.ended && !show.black && show.slide < count;
  return (
    <div className={`bo-root ${styles.show}`} data-app="slide" data-testid={testId}>
      {!info ? (
        <p className={styles.endText}>{t('slideEditor.audienceWaiting')}</p>
      ) : waiting ? (
        <p className={styles.endText} data-testid="audience-waiting">
          {waiting}
        </p>
      ) : visible ? (
        <div
          className={toolStyles.surface}
          style={{ width: box.width, height: box.height }}
          data-testid="audience-surface"
          data-cover={tools?.white ? 'white' : 'none'}
        >
          <div
            className={toolStyles.zoomed}
            style={{
              transform: zoomCss({
                scale: tools?.zoom.scale ?? 1,
                x: (tools?.zoom.x ?? 0) * box.width,
                y: (tools?.zoom.y ?? 0) * box.height,
              }),
            }}
          >
            <ShowStage
              engine={engine}
              glyphs={glyphs}
              images={images}
              cache={cache}
              pos={pos}
              from={pos.from}
              slide={page}
              width={box.width}
              narration={tools?.narration ?? true}
              still={tools?.still ?? false}
              silent={tools?.silent ?? false}
              label={t('slideEditor.slideOf', { n: show.slide + 1, total: count })}
              mediaLabels={{
                play: t('slideEditor.playMedia'),
                unsupported: t('slideEditor.mediaUnsupported'),
              }}
            />
            <LinkEcho
              engine={engine}
              cache={cache}
              tools={tools}
              slide={pos.slide}
              scale={box.width / page.width}
            />
            <InkStrokes strokes={tools?.ink ?? []} slide={page} />
          </div>
          {tools?.white && <div className={`${toolStyles.cover} ${toolStyles.coverWhite}`} />}
        </div>
      ) : (
        (show.ended || show.slide >= count) && (
          <p className={styles.endText}>{t('slideEditor.end')}</p>
        )
      )}
      {children}
    </div>
  );
}
