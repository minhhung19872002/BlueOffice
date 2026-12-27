/**
 * The File screen of BlueDoc, BlueSheet and BlueSlide (CORE-UI-002): the shared
 * `Backstage` of `@blueoffice/ui` with the pages every app has — New, Open (pinned,
 * recent, browse), Info (document properties, protection, check document,
 * versions), Save, Save As (every output format), Print, Share, Export, Close and
 * Options. The pages run the app's registered commands (closing the screen first,
 * so their dialogs and panes show over the document); a command the app does not
 * register is left out.
 */
import { useTranslation } from '@blueoffice/i18n';
import {
  dropsMacros,
  openExtensions,
  saveVariants,
  variantOf,
  type DocProperties,
  type DocPropertiesChange,
  type FolderContents,
  type InspectReport,
  type RecentFile,
  type VariantApp,
} from '@blueoffice/platform';
import {
  Backstage,
  BackstageColumns,
  BackstageCommands,
  BackstageFormats,
  BackstageRecent,
  BackstageMore,
  BackstageTemplates,
  hasIcon,
  Icon,
  setDensity,
  useDensity,
  setThemePref,
  THEME_SETTINGS,
  usePinnedFiles,
  useThemePref,
  type BackstageCommand,
  type BackstageFile,
  type BackstageFormat,
  type BackstageSection,
  type SettingStore,
} from '@blueoffice/ui';
import { FilePlus, FolderOpen, House } from 'lucide-react';
import { useCallback, useEffect, useState, type ReactNode } from 'react';
import type { CheckTab } from './CheckDocument';
import type { RecoveryCopy } from './autosaveSlots';
import type { FilePlaceAccess } from './FilePlace';
import { templatesOf } from './fileTemplates';
import { INFO_COMMANDS, InfoPage, type InfoFact } from './InfoPage';
import styles from './Editor.module.css';
import { folderList, foldersOf, recentRows } from './recentRows';
import { clampMinutes, loadAutosavePref, saveAutosavePref } from './autosavePref';

/** Access to the app's command registry. */
export interface BackstageCommandAccess {
  has(id: string): boolean;
  enabled(id: string): boolean;
  /** Runs the command; a promise settles once an asynchronous one is done. */
  run(id: string): void | Promise<unknown>;
  /** On / off state of a toggle command (Options › Display); absent: not shown as toggles. */
  checked?(id: string): boolean;
}

/** Options › Display: view toggles shown as checkboxes (where the app has them). */
const TOGGLE_GROUPS = [
  {
    id: 'display',
    commands: ['view.formattingMarks', 'view.ruler', 'view.gridlines', 'view.navigationPane'],
  },
  { id: 'proofing', commands: ['review.spelling', 'review.grammar'] },
  { id: 'advanced', commands: ['fields.toggleCodes', 'review.showEditableRegions'] },
] as const;

/** Reads / changes the document properties (`docProperties` / `setDocProperties`). */
export interface BackstagePropertiesAccess {
  load(): Promise<DocProperties | null>;
  save(change: DocPropertiesChange): Promise<DocProperties | null>;
}

/** Notes in the properties that the document was printed now (§11.1 `cp:lastPrinted`). */
export function notePrinted(properties: Pick<BackstagePropertiesAccess, 'save'> | undefined): void {
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  void properties?.save({ lastPrinted: now }).catch(() => {});
}

export type BackstagePageId =
  'home' | 'new' | 'open' | 'info' | 'saveAs' | 'print' | 'share' | 'export' | 'options';

export interface FileBackstageProps {
  app: VariantApp;
  open: boolean;
  onClose: () => void;
  commands: BackstageCommandAccess;
  /** A document is open. */
  hasDocument: boolean;
  /** Name of the open file. */
  fileName?: string;
  /** Variant of the open file (`DocInfo.variant`). */
  variant?: string | null;
  macros?: boolean;
  properties?: BackstagePropertiesAccess;
  /** Recent files and the user's settings (pinned files). */
  shell: SettingStore & {
    recentFiles(): Promise<RecentFile[]>;
    listFolder?(path: string, extensions: readonly string[]): Promise<FolderContents>;
  };
  /** Starts a file from the template `id`, called `name` (absent: only a blank one). */
  onTemplate?: (id: string, name: string) => void;
  /** Opens a recent / pinned file by path (absent: the platform cannot, e.g. the web). */
  openPath?: (path: string) => void;
  /** Save As one of the app's document types (`saveVariants`, or `odf`). */
  onSaveAs: (ext: string) => void;
  /** The organization's ODF default (`organizationOdf`): offered as one more type. */
  odf?: 'odt' | 'ods' | 'odp' | null;
  /** Embedding host: Share / Close. */
  onShare?: () => void;
  onCloseDocument?: () => void;
  /** Print settings and preview shown on the Print page (absent: the print commands). */
  printPage?: ReactNode;
  /** The app's own settings under Options › Advanced. */
  advancedOptions?: ReactNode;
  /** Where the file is, shown on the Info page. */
  place?: FilePlaceAccess;
  /** What the file contains that others may not be meant to see, and the dialog about it. */
  check?: { inspect(): Promise<InspectReport | null>; open(tab: CheckTab): void };
  /** Copies kept of documents that were not saved. */
  copies?: { list(): Promise<RecoveryCopy[]>; open(copy: RecoveryCopy): void };
  /** Counts of the document shown with its properties (pages, words, slides). */
  facts?: readonly InfoFact[];
  /** Page shown when the screen opens. */
  initialPage?: BackstagePageId;
}

/** i18n key of each command shown on a page. */
const COMMAND_LABELS: Record<string, string> = {
  'file.new': 'commands.file.new',
  'file.sendCopy': 'backstage.share.sendCopy',
  'file.sendPdf': 'backstage.share.sendPdf',
  'file.recoverUnsaved': 'commands.file.recoverUnsaved',
  'file.newFromTemplate': 'commands.file.newFromTemplate',
  'file.open': 'commands.file.open',
  'file.openSample': 'commands.file.openSample',
  'file.editTemplate': 'fileVariants.editTemplate',
  'file.themeFile': 'fileVariants.applyThemeFile',
  'file.protect': 'protect.cmd.protect',
  'review.savePassword': 'commands.review.savePassword',
  'file.savePassword': 'commands.review.savePassword',
  'review.protectSheet': 'sheetRibbon.cmd.review.protectSheet',
  'review.protectWorkbook': 'sheetRibbon.cmd.review.protectWorkbook',
  'review.checkDocument': 'backstage.info.check.inspector',
  'review.versions': 'versions.title',
  'file.sign': 'commands.file.sign',
  'file.signLine': 'commands.file.signLine',
  'file.verifySignatures': 'commands.file.verifySignatures',
  'file.print': 'backstage.print.preview',
  'file.printNow': 'commands.file.printNow',
  'file.exportPdf': 'commands.file.exportPdf',
  'file.exportPdfOptions': 'commands.file.exportPdfOptions',
  'file.exportSignedPdf': 'commands.file.exportSignedPdf',
  'file.exportPng': 'slideEditor.exportPng',
  'file.exportVideo': 'slideEditor.exportVideo',
  'file.exportDocs': 'slideExport.title',
  'file.saveCsv': 'sheetEditor.saveCsv',
  'file.saveHtml': 'webFormats.saveHtml',
  'file.saveMht': 'webFormats.saveMht',
  'file.saveFlatXml': 'webFormats.saveFlatXml',
  'file.saveEpub': 'webFormats.saveEpub',
  'file.saveSlk': 'tabularFormats.saveSlk',
  'file.saveDif': 'tabularFormats.saveDif',
  'file.savePrn': 'tabularFormats.savePrn',
  'file.saveThemeFile': 'fileVariants.saveThemeFile',
  'design.saveThemeFile': 'fileVariants.saveThemeFile',
  'view.toggleLanguage': 'backstage.options.language',
  'view.toggleTheme': 'backstage.options.theme',
  'review.autoCorrect': 'commands.review.autoCorrect',
  'review.spelling': 'commands.review.spelling',
  'review.spellingDialog': 'commands.review.spellingDialog',
  'review.language': 'backstage.options.proofingLanguage',
  'file.checkUpdates': 'commands.file.checkUpdates',
  'options.shortcuts': 'commands.options.shortcuts',
  'options.customizeRibbon': 'commands.options.customizeRibbon',
  'options.customizeQat': 'commands.options.customizeQat',
};

/** Commands of each page, in order (the ones the app registers are shown). */
export const BACKSTAGE_COMMANDS: Record<
  'new' | 'browse' | 'info' | 'print' | 'share' | 'export' | 'options',
  readonly string[]
> = {
  new: ['file.new', 'file.newFromTemplate'],
  browse: ['file.open', 'file.openSample', 'file.editTemplate', 'file.themeFile'],
  info: [...INFO_COMMANDS.protect, ...INFO_COMMANDS.check, ...INFO_COMMANDS.manage],
  print: ['file.print', 'file.printNow'],
  share: ['file.sendCopy', 'file.sendPdf'],
  export: [
    'file.exportPdf',
    'file.exportPdfOptions',
    'file.exportSignedPdf',
    'file.exportPng',
    'file.exportVideo',
    'file.exportDocs',
    'file.saveCsv',
    'file.saveThemeFile',
    'design.saveThemeFile',
  ],
  options: [
    'view.toggleLanguage',
    'view.toggleTheme',
    'review.autoCorrect',
    'review.spelling',
    'review.spellingDialog',
    'review.language',
    'options.shortcuts',
    'options.customizeRibbon',
    'options.customizeQat',
    'file.checkUpdates',
  ],
};

/** Other output formats of each app, beside its document types: (command, extension). */
export const OTHER_FORMATS: Record<VariantApp, readonly (readonly [string, string])[]> = {
  doc: [
    ['file.exportPdf', 'pdf'],
    // Web page, single-file web page, Flat OPC (CORE-FMT-003).
    ['file.saveHtml', 'html'],
    ['file.saveMht', 'mht'],
    ['file.saveFlatXml', 'xml'],
    // EPUB 3 publication (CORE-FMT-004).
    ['file.saveEpub', 'epub'],
  ],
  sheet: [
    ['file.saveCsv', 'csv'],
    ['file.exportPdf', 'pdf'],
    ['file.saveHtml', 'html'],
    ['file.saveMht', 'mht'],
    ['file.saveFlatXml', 'xml'],
    // The current sheet as SYLK, DIF, formatted text (CORE-FMT-004).
    ['file.saveSlk', 'slk'],
    ['file.saveDif', 'dif'],
    ['file.savePrn', 'prn'],
    ['file.saveThemeFile', 'thmx'],
  ],
  slide: [
    ['file.exportPdf', 'pdf'],
    ['file.exportPng', 'png'],
    ['file.exportVideo', 'gif'],
    ['file.saveFlatXml', 'xml'],
    ['design.saveThemeFile', 'thmx'],
  ],
};

/** Templates shown on the Home page beside the blank file. */
const HOME_TEMPLATES = 4;

/** Files offered while looking into a folder. */
const FOLDER_EXTENSIONS: Readonly<Record<VariantApp, readonly string[]>> = {
  doc: [...openExtensions('doc'), '.doc', '.dot', '.odt'],
  sheet: [...openExtensions('sheet'), '.xlsb', '.xls', '.ods', '.csv'],
  slide: [...openExtensions('slide'), '.ppt', '.odp'],
};

const DENSITIES = ['normal', 'compact', 'touch'] as const;

/** The File screen of an app. */
export function FileBackstage(p: FileBackstageProps) {
  const { t, i18n } = useTranslation();
  const { app, open, onClose, commands } = p;
  const [page, setPage] = useState<string>(p.initialPage ?? (p.hasDocument ? 'info' : 'home'));
  const [props, setProps] = useState<DocProperties | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const [report, setReport] = useState<InspectReport | null>(null);
  const [copies, setCopies] = useState<RecoveryCopy[]>([]);
  const [recent, setRecent] = useState<RecentFile[]>([]);
  /** When the screen opened: today's files are those since that day began. */
  const [openedAt, setOpenedAt] = useState(0);
  /** The folder looked into on the Open page. */
  const [folder, setFolder] = useState<FolderContents | null>(null);
  const { pinned, toggle } = usePinnedFiles(p.shell, app);
  const density = useDensity();
  /** Options › Save: AutoRecover on / off and its interval. */
  const [autosave, setAutosave] = useState(() => loadAutosavePref() ?? { on: true, minutes: 10 });
  const changeAutosave = (next: { on: boolean; minutes: number }) => {
    setAutosave(next);
    saveAutosavePref(next);
  };
  /** Re-reads the Display toggles after one is changed. */
  const [, setToggleTick] = useState(0);
  // Options checkboxes being changed: the value chosen, shown until the command is done.
  const [pendingToggles, setPendingToggles] = useState<Record<string, boolean>>({});
  const themeSetting = useThemePref('auto');
  const { properties, shell, hasDocument, place } = p;
  // Each time the screen opens: the start page (set while rendering), then the
  // properties and the recent files.
  const [wasOpen, setWasOpen] = useState(open);
  if (wasOpen !== open) {
    setWasOpen(open);
    if (open) {
      setPage(p.initialPage ?? (hasDocument ? 'info' : 'home'));
      setProps(null);
      setReport(null);
      setFolder(null);
    }
  }
  useEffect(() => {
    if (!open) return undefined;
    let live = true;
    void Promise.resolve(place && hasDocument ? place.path() : null).then(
      (v) => live && setPath(v),
    );
    void shell.recentFiles().then(
      (r) => {
        if (!live) return;
        setOpenedAt(Date.now());
        setRecent(r);
      },
      () => {},
    );
    if (properties && hasDocument) {
      void properties.load().then(
        (v) => live && setProps(v),
        () => {},
      );
    }
    return () => {
      live = false;
    };
    // Read once as the screen opens; the access may be another object on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, properties, shell, hasDocument]);

  // What the Info page tells about the file, while that page is shown.
  const informs = open && hasDocument && page === 'info';
  useEffect(() => {
    if (!informs) return undefined;
    let live = true;
    void p.check?.inspect().then(
      (r) => live && setReport(r),
      () => {},
    );
    void p.copies?.list().then(
      (c) => live && setCopies(c),
      () => {},
    );
    return () => {
      live = false;
    };
    // Once each time the page is shown, as above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [informs]);

  const runAndClose = useCallback(
    (id: string) => {
      onClose();
      commands.run(id);
    },
    [onClose, commands],
  );
  const list = (ids: readonly string[]): BackstageCommand[] =>
    ids
      .filter((id) => commands.has(id))
      // `review.savePassword` and `file.savePassword` are the same command in different apps.
      .filter((id, _, all) => !(id === 'file.savePassword' && all.includes('review.savePassword')))
      .map((id) => ({
        id,
        label: t(COMMAND_LABELS[id] ?? id),
        description: i18n.exists(describeKey(id)) ? t(describeKey(id)) : undefined,
        icon: iconOf(id),
        enabled: commands.enabled(id),
        onSelect: () => runAndClose(id),
      }));

  // Open and Home: the pinned files and the recent ones of the app.
  const time = (at: number) =>
    new Date(at).toLocaleString(i18n.language, { dateStyle: 'short', timeStyle: 'short' });
  const files = recentRows(app, recent, pinned, openedAt, {
    time,
    group: (g) => t(`backstage.open.groups.${g}`),
  });
  const lookInto = (to: string | null) => {
    if (to === null || !shell.listFolder) {
      setFolder(null);
      return;
    }
    void shell.listFolder(to, FOLDER_EXTENSIONS[app]).then(setFolder, () => setFolder(null));
  };
  const openFile = (f: BackstageFile) => {
    if (!p.openPath) return;
    onClose();
    p.openPath(f.id);
  };

  // Save As: the app's document types, then the other formats.
  const current = variantOf(p.variant)?.ext;
  const types: BackstageFormat[] = saveVariants(app).map((v) => ({
    id: v.ext,
    label: t(`fileVariants.types.${v.ext}`),
    ext: `.${v.ext}`,
    current: v.ext === current,
    note: dropsMacros(p.macros, v.ext) ? t('fileVariants.macroDropped') : undefined,
    enabled: hasDocument,
    onSelect: () => {
      onClose();
      p.onSaveAs(v.ext);
    },
  }));
  // The organization's default format when it is ODF (BlueAdmin policy).
  if (p.odf)
    types.push({
      id: p.odf,
      label: t(`fileVariants.types.${p.odf}`),
      ext: `.${p.odf}`,
      note: t(`fileVariants.odfNote.${p.odf}`),
      enabled: hasDocument,
      onSelect: () => {
        onClose();
        p.onSaveAs(p.odf!);
      },
    });
  const others: BackstageFormat[] = OTHER_FORMATS[app]
    .filter(([id]) => commands.has(id))
    .map(([id, ext]) => ({
      id,
      label: t(`backstage.formats.${ext}`),
      ext: `.${ext}`,
      enabled: commands.enabled(id),
      onSelect: () => runAndClose(id),
    }));

  const saveProps = (field: string, value: string) => {
    if (!properties) return;
    void properties.save({ [field]: value }).then(
      (v) => v && setProps(v),
      () => {},
    );
  };
  const infoPage = (
    <InfoPage
      app={app}
      name={p.fileName ?? ''}
      path={path}
      place={place}
      properties={props}
      onProperty={saveProps}
      facts={p.facts}
      list={list}
      check={p.check && { report, open: (tab) => (onClose(), p.check?.open(tab)) }}
      copies={copies}
      onCopy={(copy) => (onClose(), p.copies?.open(copy))}
    />
  );
  const ways = list(BACKSTAGE_COMMANDS.new);
  const blank = ways.find((c) => c.id === 'file.new');
  const moreWays = ways.filter((c) => c !== blank);
  const cards = p.onTemplate
    ? templatesOf(app, i18n.language).map((x) => ({
        id: x.id,
        name: t(x.name),
        detail: x.detail && t(x.detail),
        picture: x.picture,
        onSelect: () => {
          onClose();
          p.onTemplate?.(x.id, t(x.name));
        },
      }))
    : [];
  const blankCard = blank && { label: t(`backstage.blank.${app}`), command: blank };
  const newFile = (
    <>
      <BackstageTemplates
        app={app}
        blank={blankCard}
        templates={cards}
        search={t('backstage.new.search')}
        noMatch={t('backstage.new.noMatch')}
      />
      {cards.length === 0 && moreWays.length > 0 && <BackstageCommands commands={moreWays} />}
    </>
  );

  const optionCommands = list(BACKSTAGE_COMMANDS.options);
  // Options checkboxes: each group with the commands this app has.
  const toggleGroups = commands.checked
    ? TOGGLE_GROUPS.map((g) => ({
        id: g.id,
        ids: g.commands.filter((id) => commands.has(id)),
      })).filter((g) => g.ids.length > 0)
    : [];
  const optionsPage = (
    <>
      <BackstageCommands title={t('backstage.options.general')} commands={optionCommands} />
      {p.app === 'doc' && (
        <fieldset className={styles.optionToggles} data-testid="backstage-save-options">
          <legend>{t('backstage.options.save')}</legend>
          <label>
            <input
              type="checkbox"
              data-testid="backstage-autosave"
              checked={autosave.on}
              onChange={(e) => changeAutosave({ ...autosave, on: e.target.checked })}
            />
            {t('backstage.options.autosave')}
            <input
              type="number"
              min={1}
              max={120}
              data-testid="backstage-autosave-minutes"
              aria-label={t('backstage.options.autosaveMinutes')}
              disabled={!autosave.on}
              value={autosave.minutes}
              onChange={(e) =>
                changeAutosave({ ...autosave, minutes: clampMinutes(Number(e.target.value)) })
              }
              style={{ width: '5em' }}
            />
            {t('backstage.options.minutes')}
          </label>
        </fieldset>
      )}
      {p.app === 'doc' && (
        // Trust Center: what BlueOffice does with active and external content (fixed, not settings).
        <section className={styles.optionToggles} data-testid="backstage-trust">
          <h3>{t('backstage.options.trust.title')}</h3>
          <ul>
            <li>{t('backstage.options.trust.macros')}</li>
            <li>{t('backstage.options.trust.external')}</li>
            <li>{t('backstage.options.trust.files')}</li>
          </ul>
        </section>
      )}
      {hasDocument &&
        toggleGroups.map((g) => (
          <fieldset key={g.id} className={styles.optionToggles} data-testid={`backstage-${g.id}`}>
            <legend>{t(`backstage.options.${g.id}`)}</legend>
            {g.ids.map((id) => (
              <label key={id}>
                <input
                  type="checkbox"
                  data-option={id}
                  checked={pendingToggles[id] ?? commands.checked?.(id) ?? false}
                  disabled={!commands.enabled(id)}
                  onChange={(e) => {
                    const value = e.target.checked;
                    setPendingToggles((m) => ({ ...m, [id]: value }));
                    // Some toggles ask the engine: the real state is shown once done.
                    void Promise.resolve(commands.run(id)).finally(() => {
                      setPendingToggles(({ [id]: _, ...rest }) => rest);
                      setToggleTick((n) => n + 1);
                    });
                  }}
                />
                {t(`backstage.options.toggles.${id.replace('.', '_')}`)}
              </label>
            ))}
          </fieldset>
        ))}
      {p.advancedOptions && (
        <fieldset className={styles.optionToggles} data-testid="backstage-advanced-options">
          <legend>{t('backstage.options.advanced')}</legend>
          {p.advancedOptions}
        </fieldset>
      )}
      <div>
        <label>
          {t('backstage.options.themeLabel')}{' '}
          <select
            data-testid="backstage-theme"
            value={themeSetting}
            onChange={(e) => setThemePref(e.target.value as (typeof THEME_SETTINGS)[number])}
          >
            {THEME_SETTINGS.map((th) => (
              <option key={th} value={th}>
                {t(`backstage.options.themes.${th}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div>
        <label>
          {t('backstage.options.density')}{' '}
          <select
            data-testid="backstage-density"
            value={density}
            onChange={(e) => setDensity(e.target.value as (typeof DENSITIES)[number])}
          >
            {DENSITIES.map((d) => (
              <option key={d} value={d}>
                {t(`backstage.options.densities.${d}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
    </>
  );

  const recentFiles = (grouped: boolean) => (
    <BackstageRecent
      app={app}
      files={files}
      folders={shell.listFolder && p.openPath ? foldersOf(files) : undefined}
      folder={folder && folderList(folder, pinned, time)}
      onFolder={lookInto}
      canOpen={!!p.openPath}
      onOpen={openFile}
      onTogglePin={(f) => toggle({ name: f.name, path: f.id })}
      grouped={grouped}
      labels={{
        recent: t('backstage.open.recentTab'),
        pinned: t('backstage.open.pinnedTab'),
        folders: t('backstage.open.foldersTab'),
        search: t('backstage.open.search'),
        name: t('backstage.open.name'),
        time: t(folder ? 'backstage.open.modified' : 'backstage.open.opened'),
        empty: t('backstage.open.noRecent'),
        noPinned: t('backstage.open.noPinned'),
        noMatch: t('backstage.open.noMatch'),
        pin: t('backstage.open.pin'),
        unpin: t('backstage.open.unpin'),
        up: t('backstage.open.up'),
      }}
    />
  );

  const sections: BackstageSection[] = [
    // Home: a new document, browsing and the recent files on one page.
    {
      id: 'home',
      label: t('backstage.nav.home'),
      icon: <House size={18} />,
      content: (
        <>
          <BackstageTemplates
            app={app}
            title={t('backstage.nav.new')}
            blank={blankCard}
            templates={cards.slice(0, HOME_TEMPLATES)}
            more={{ label: t('backstage.new.more'), onSelect: () => setPage('new') }}
          />
          {recentFiles(false)}
          <BackstageMore label={t('backstage.open.more')} onSelect={() => setPage('open')} />
        </>
      ),
    },
    {
      id: 'new',
      label: t('backstage.nav.new'),
      icon: <FilePlus size={18} />,
      content: newFile,
    },
    {
      id: 'open',
      label: t('backstage.nav.open'),
      icon: <FolderOpen size={18} />,
      content: (
        <BackstageColumns
          sideFirst
          side={
            <BackstageCommands
              title={t('backstage.open.browse')}
              commands={[
                ...(shell.listFolder && p.openPath
                  ? [
                      {
                        id: 'open.documents',
                        label: t('backstage.open.documents'),
                        icon: iconOf('file.open'),
                        onSelect: () => lookInto(''),
                      },
                    ]
                  : []),
                ...list(BACKSTAGE_COMMANDS.browse),
              ]}
            />
          }
          main={recentFiles(true)}
        />
      ),
    },
    {
      id: 'info',
      label: t('backstage.nav.info'),
      ruled: true,
      enabled: hasDocument,
      content: infoPage,
    },
    {
      id: 'save',
      label: t('backstage.nav.save'),
      command: 'file.save',
      enabled: commands.has('file.save') && commands.enabled('file.save'),
      onSelect: () => commands.run('file.save'),
    },
    // Save a Copy: a new file; the open document keeps its name and place.
    ...(commands.has('file.saveCopy')
      ? [
          {
            id: 'saveCopy',
            label: t('backstage.nav.saveCopy'),
            command: 'file.saveCopy',
            enabled: commands.enabled('file.saveCopy'),
            onSelect: () => commands.run('file.saveCopy'),
          },
        ]
      : []),
    {
      id: 'saveAs',
      label: t('backstage.nav.saveAs'),
      enabled: hasDocument,
      content: (
        <BackstageFormats
          groups={[
            { title: t('backstage.saveAs.types'), formats: types },
            { title: t('backstage.saveAs.other'), formats: others },
          ]}
        />
      ),
    },
    {
      id: 'print',
      label: t('backstage.nav.print'),
      enabled: hasDocument,
      content: p.printPage ?? <BackstageCommands commands={list(BACKSTAGE_COMMANDS.print)} />,
    },
    {
      id: 'share',
      label: t('backstage.nav.share'),
      enabled: hasDocument,
      content: (
        <BackstageCommands
          empty={t('backstage.share.unavailable')}
          commands={[
            ...(p.onShare
              ? [
                  {
                    id: 'host.share',
                    label: t('host.share'),
                    description: t('backstage.share.describe'),
                    onSelect: () => {
                      onClose();
                      p.onShare?.();
                    },
                  },
                ]
              : []),
            ...list(BACKSTAGE_COMMANDS.share),
          ]}
        />
      ),
    },
    {
      id: 'export',
      label: t('backstage.nav.export'),
      enabled: hasDocument,
      content: <BackstageCommands commands={list(BACKSTAGE_COMMANDS.export)} />,
    },
    ...(commands.has('file.close')
      ? [
          {
            id: 'close',
            label: t('backstage.nav.close'),
            command: 'file.close',
            enabled: hasDocument,
            onSelect: () => void commands.run('file.close'),
          },
        ]
      : []),
    ...(p.onCloseDocument
      ? [
          {
            id: 'close',
            label: t('backstage.nav.close'),
            command: 'host.close',
            onSelect: p.onCloseDocument,
          },
        ]
      : []),
    {
      id: 'options',
      label: t('backstage.nav.options'),
      bottom: true,
      content: optionsPage,
    },
  ];
  return (
    <Backstage
      open={open}
      onClose={onClose}
      sections={sections}
      page={page}
      onPageChange={setPage}
      heading={p.fileName}
      labels={{ title: t('ribbon.tabs.file'), back: t('backstage.back') }}
    />
  );
}

/** i18n key of a command's description (`file.new` → `backstage.describe.file_new`). */
const describeKey = (id: string) => `backstage.describe.${id.replace('.', '_')}`;

/** The drawings of the Info page, else the icon of the command. */
const INFO_ICONS: Record<string, string> = {
  'file.protect': 'info.restrict',
  'review.savePassword': 'info.password',
  'file.savePassword': 'info.password',
  'file.sign': 'info.sign',
  'file.signLine': 'info.sign',
  'file.verifySignatures': 'info.verify',
  'review.checkDocument': 'info.check',
  'review.versions': 'info.manage',
  'file.recoverUnsaved': 'info.recover',
};
function iconOf(id: string): ReactNode {
  const name = INFO_ICONS[id] ?? id;
  return hasIcon(name) ? <Icon name={name} size={24} /> : undefined;
}
