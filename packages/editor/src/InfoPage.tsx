/**
 * The Info page of the File screen: the file and its place, the large buttons with their menus
 * (protect, check for issues, manage) and the properties of the document beside them.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { DocProperties, FileTimes, InspectReport, VariantApp } from '@blueoffice/platform';
import {
  BackstageColumns,
  BackstageProperties,
  BackstageTiles,
  Icon,
  type BackstageCommand,
  type BackstageField,
  type BackstageFieldGroup,
} from '@blueoffice/ui';
import { FolderOpen } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CheckTab } from './CheckDocument';
import type { RecoveryCopy } from './autosaveSlots';
import { FilePlace, type FilePlaceAccess } from './FilePlace';
import styles from './InfoPage.module.css';

/** The menus of the large buttons (the commands the app registers are shown). */
export const INFO_COMMANDS = {
  protect: [
    'file.protect',
    'review.savePassword',
    'file.savePassword',
    'review.protectSheet',
    'review.protectWorkbook',
    'file.sign',
    'file.signLine',
    'file.verifySignatures',
  ],
  check: ['review.checkDocument'],
  manage: ['review.versions', 'file.recoverUnsaved'],
} as const satisfies Record<string, readonly string[]>;

/** A count of the document (pages, words, slides). */
export interface InfoFact {
  id: 'pages' | 'words' | 'slides';
  value: number;
}

export interface InfoPageProps {
  app: VariantApp;
  name: string;
  path: string | null;
  place?: FilePlaceAccess;
  /** null while they are read. */
  properties: DocProperties | null;
  onProperty: (id: string, value: string) => void;
  facts?: readonly InfoFact[];
  list: (ids: readonly string[]) => BackstageCommand[];
  check?: { report: InspectReport | null; open: (tab: CheckTab) => void };
  copies: readonly RecoveryCopy[];
  onCopy: (copy: RecoveryCopy) => void;
}

export function InfoPage(p: InfoPageProps) {
  const { t } = useTranslation();
  const { check, copies } = p;
  const found = [
    ...(check?.report?.inspector ?? [])
      .filter((f) => f.count > 0 && !f.pending)
      .map((f) => t(`inspect.category.${f.category}`)),
    ...(check?.report?.issueCount ? [t('backstage.info.check.hardToRead')] : []),
  ];
  const tiles = [
    {
      id: 'protect',
      label: t(`backstage.info.protect.label.${p.app}`),
      icon: <Icon name="info.protect" size={32} />,
      heading: t(`backstage.info.protect.heading.${p.app}`),
      text: t('backstage.info.protect.text'),
      commands: p.list(INFO_COMMANDS.protect),
    },
    {
      id: 'check',
      label: t('backstage.info.check.label'),
      icon: <Icon name="info.check" size={32} />,
      heading: t(`backstage.info.check.heading.${p.app}`),
      text:
        found.length > 0 ? (
          <>
            {t('backstage.info.check.contains')}
            <ul>
              {found.map((x) => (
                <li key={x}>{x}</li>
              ))}
            </ul>
          </>
        ) : (
          t(check && !check.report ? 'inspect.checking' : 'backstage.info.check.none')
        ),
      commands: [
        ...p.list(INFO_COMMANDS.check),
        ...(check
          ? (['accessibility', 'compatibility'] as const).map((tab) => ({
              id: `check.${tab}`,
              label: t(`backstage.info.check.${tab}`),
              description: t(`backstage.info.check.about.${tab}`),
              icon: <Icon name={`info.${tab}`} size={24} />,
              onSelect: () => check.open(tab),
            }))
          : []),
      ],
    },
    {
      id: 'manage',
      label: t(`backstage.info.manage.label.${p.app}`),
      icon: <Icon name="info.manage" size={32} />,
      heading: t(`backstage.info.manage.heading.${p.app}`),
      text:
        copies.length > 0 ? (
          <>
            {t('backstage.info.manage.kept')}
            <ul>
              {copies.map((c) => (
                <li key={c.id}>{c.name}</li>
              ))}
            </ul>
          </>
        ) : (
          t('backstage.info.manage.none')
        ),
      commands: [
        ...p.list(INFO_COMMANDS.manage),
        ...copies.map((c) => ({
          id: `copy.${c.id}`,
          label: t('backstage.info.manage.open', { name: c.name }),
          icon: <Icon name="info.recover" size={24} />,
          onSelect: () => p.onCopy(c),
        })),
      ],
    },
  ];
  return (
    <BackstageColumns
      head={<FilePlace name={p.name} path={p.path} access={p.place} />}
      main={<BackstageTiles title={t('backstage.info.actions')} tiles={tiles} />}
      side={p.properties && <Properties {...p} values={p.properties} />}
    />
  );
}

function Properties(p: InfoPageProps & { values: DocProperties }) {
  const { t, i18n } = useTranslation();
  const [all, setAll] = useState(false);
  const { values: v, place, path } = p;
  const times = useFileTimes(place, path);
  const label = (id: string) => t(`backstage.props.${id}`);
  const typed = (id: keyof DocProperties & string, more?: Partial<BackstageField>) => ({
    id,
    label: label(id),
    // A host may leave empty properties out.
    value: String(v[id] ?? ''),
    placeholder: t('backstage.info.add'),
    ...more,
  });
  const read = (id: string, value: string | undefined, more?: Partial<BackstageField>) => ({
    id,
    label: label(id),
    value: value ?? '',
    readOnly: true,
    ...more,
  });
  const comments = typed('comments', { multiline: true });
  const groups: BackstageFieldGroup[] = [
    {
      id: 'properties',
      title: t('backstage.info.properties'),
      fields: [
        read(
          'size',
          size(place?.size?.() ?? v.size, i18n.language) || t('backstage.info.notSaved'),
        ),
        ...(p.facts ?? []).map((f) => read(f.id, f.value.toLocaleString(i18n.language))),
        typed('title'),
        typed('keywords'),
        ...(p.app === 'doc' ? [comments] : []),
        ...(p.app !== 'doc' || all ? [typed('category')] : []),
        ...(all
          ? [
              ...(p.app === 'doc' ? [] : [comments]),
              typed('subject'),
              typed('status'),
              typed('company'),
              typed('manager'),
              read('revision', v.revision),
            ]
          : []),
      ],
    },
    {
      id: 'dates',
      title: t('backstage.info.dates'),
      fields: [
        read('modified', date(v.modified || times?.modified, i18n.language)),
        read('created', date(v.created || times?.created, i18n.language)),
        read('lastPrinted', date(v.lastPrinted, i18n.language) || t('backstage.info.never')),
      ],
    },
    {
      id: 'people',
      title: t('backstage.info.people'),
      fields: [
        typed('author', { person: true }),
        read('lastModifiedBy', v.lastModifiedBy, { person: true }),
      ],
    },
    ...(path && place?.reveal
      ? [
          {
            id: 'documents',
            title: t('backstage.info.documents'),
            fields: [],
            more: (
              <button
                type="button"
                className={styles.link}
                data-testid="info-open-place"
                onClick={() => void place.reveal?.(path).catch(() => {})}
              >
                <FolderOpen size={16} aria-hidden />
                {t('backstage.place.open')}
              </button>
            ),
          },
        ]
      : []),
  ];
  return (
    <>
      <BackstageProperties groups={groups} onChange={p.onProperty} />
      <button
        type="button"
        className={styles.link}
        aria-expanded={all}
        data-testid="info-all-properties"
        onClick={() => setAll(!all)}
      >
        {t(all ? 'backstage.info.showFewer' : 'backstage.info.showAll')}
      </button>
    </>
  );
}

/** The times the file system keeps of the file at `path`: what a file without dates shows. */
function useFileTimes(place: FilePlaceAccess | undefined, path: string | null): FileTimes | null {
  const [known, setKnown] = useState<{ path: string; times: FileTimes } | null>(null);
  const read = place?.times;
  useEffect(() => {
    if (!path || !read) return undefined;
    let live = true;
    void read(path).then(
      (times) => live && setKnown({ path, times }),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [path, read]);
  return known && known.path === path ? known.times : null;
}

/** A date of the properties (W3CDTF) or of the file system as a local date and time. */
function date(v: string | number | null | undefined, lang: string): string {
  if (!v) return '';
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return String(v);
  // Today and yesterday by their names.
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const ago = Math.round((day(new Date()) - day(d)) / 86_400_000);
  if (ago !== 0 && ago !== 1)
    return d.toLocaleString(lang, {
      year: 'numeric',
      month: 'numeric',
      day: 'numeric',
      hour: 'numeric',
      minute: '2-digit',
    });
  const name = new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(-ago, 'day');
  const time = d.toLocaleTimeString(lang, { timeStyle: 'short' });
  return `${name.charAt(0).toLocaleUpperCase(lang)}${name.slice(1)}, ${time}`;
}

/** Bytes as people read them; empty for none. */
export function size(bytes: number, lang: string): string {
  if (!bytes) return '';
  const units = ['B', 'KB', 'MB', 'GB'];
  let n = bytes;
  let unit = 0;
  while (n >= 1000 && unit < units.length - 1) {
    n /= 1024;
    unit++;
  }
  const digits = unit > 0 && n < 100 ? 1 : 0;
  return `${n.toLocaleString(lang, { maximumFractionDigits: digits })} ${units[unit]}`;
}
