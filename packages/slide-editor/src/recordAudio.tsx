/** Insert › Audio › Record Audio: a sound from the microphone, heard before it goes on the slide. */
import { useTranslation } from '@blueoffice/i18n';
import type {
  MediaCaptureService,
  MediaCaptureSession,
  RecordedClip,
  SegmentRecorder,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import { formatElapsed } from './show';
import styles from './homeMenus.module.css';

/** The file ending of a recorded sound (`audio/webm;codecs=opus` → `webm`). */
export function soundExtension(mime: string): string {
  const kind = (mime.split(';')[0] ?? '').trim();
  return (
    { 'audio/wav': 'wav', 'audio/ogg': 'ogg', 'audio/mp4': 'm4a', 'audio/mpeg': 'mp3' }[kind] ??
    'webm'
  );
}

export function RecordAudioDialog({
  media,
  onInsert,
  onClose,
}: {
  media: MediaCaptureService;
  onInsert: (bytes: Uint8Array, name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(() => t('slideMenus.soundName'));
  const [phase, setPhase] = useState<'ready' | 'opening' | 'recording'>('ready');
  const [clip, setClip] = useState<{ clip: RecordedClip; ms: number; url: string } | null>(null);
  const [error, setError] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const session = useRef<MediaCaptureSession | null>(null);
  const segment = useRef<SegmentRecorder | null>(null);
  const alive = useRef(true);
  const url = useRef<string | null>(null);
  const forget = () => {
    if (url.current) URL.revokeObjectURL(url.current);
    url.current = null;
  };
  // Closed while recording: the microphone is released and nothing is kept.
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      segment.current?.cancel();
      session.current?.close();
      forget();
    };
  }, []);
  useEffect(() => {
    if (phase !== 'recording') return;
    const start = Date.now();
    const id = window.setInterval(() => setElapsed(Date.now() - start), 250);
    return () => window.clearInterval(id);
  }, [phase]);

  const record = async () => {
    setError(false);
    setPhase('opening');
    forget();
    setClip(null);
    setElapsed(0);
    try {
      const s = await media.open({ audio: true, video: false });
      if (!alive.current) {
        s.close();
        return;
      }
      session.current = s;
      segment.current = s.segment();
      setPhase('recording');
    } catch {
      if (!alive.current) return;
      setError(true);
      setPhase('ready');
    }
  };
  const stop = async () => {
    const s = segment.current;
    segment.current = null;
    const done = await s?.stop().catch(() => null);
    session.current?.close();
    session.current = null;
    if (!alive.current) return;
    setPhase('ready');
    if (done?.audio) {
      url.current = URL.createObjectURL(
        new Blob([done.audio.bytes.slice()], { type: done.audio.mime }),
      );
      setClip({ clip: done.audio, ms: done.durationMs, url: url.current });
    } else setError(true);
  };
  const recording = phase === 'recording';
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideMenus.recordAudioTitle')}
      testId="record-audio"
      width={360}
      footer={
        <>
          <button
            type="button"
            disabled={!clip}
            onClick={() => {
              if (clip)
                onInsert(
                  clip.clip.bytes,
                  `${name.trim() || t('slideMenus.soundName')}.${soundExtension(clip.clip.mime)}`,
                );
            }}
          >
            {t('slideMenus.insert')}
          </button>
          <button type="button" onClick={onClose}>
            {t('showRecord.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.record}>
        <label>
          {t('slideMenus.name')}
          <input value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <p role="status">
          {t('slideMenus.length', { time: formatElapsed(clip && !recording ? clip.ms : elapsed) })}
        </p>
        <button
          type="button"
          disabled={phase === 'opening'}
          onClick={() => void (recording ? stop() : record())}
        >
          {t(recording ? 'recordTab.stop' : 'slideMenus.record')}
        </button>
        {/* A sound just recorded has no captions. */}
        {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
        {clip && <audio controls src={clip.url} aria-label={name} />}
        {error && <p role="alert">{t('slideMenus.noMicrophone')}</p>}
      </div>
    </Dialog>
  );
}
