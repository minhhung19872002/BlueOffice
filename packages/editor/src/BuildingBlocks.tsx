/**
 * Building blocks (DOC-BB-001): gallery dropdowns of the Insert tab (building blocks,
 * headers, footers, page numbers, cover pages) with previews drawn by the engine, the
 * "save selection as building block" dialog and the Organizer. The blocks live in the
 * document's glossary part (ECMA-376 Part 1, §17.12), in the user's building blocks
 * file kept through the platform, and in the library shipped with BlueDoc.
 */
import { useTranslation } from '@blueoffice/i18n';
import {
  BLOCK_GALLERIES,
  type BlockBehavior,
  type BlockGalleryGroup,
  type BlockInfo,
  type BlockSpec,
  type BlockStore,
  blocksOfGroup,
  type EditableDocProperty,
  type EditCommand,
  type EditResult,
} from '@blueoffice/platform';
import { Dialog, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useId, useState } from 'react';
import { autoTextTipsOn, setAutoTextTips } from './AutoTextTip';
import { blockDescription, blockLabel, categoryLabel } from './builtinBlocks';
import own from './BuildingBlocks.module.css';
import styles from './Editor.module.css';
import type { EditorState } from './store';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const BEHAVIORS: BlockBehavior[] = ['content', 'p', 'pg'];

/** Errors of the building block commands that have a message of their own. */
const BLOCK_ERRORS = [
  'noBlock',
  'badName',
  'badGallery',
  'emptySelection',
  'builtinBlock',
  'noAutoText',
  'bodyOnly',
  'badFile',
] as const;

/** i18n key of a building block command error (null: not one of them). */
export function blockErrorKey(error: string | null | undefined): string | null {
  return error && (BLOCK_ERRORS as readonly string[]).includes(error)
    ? `blocks.errors.${error}`
    : null;
}

/** i18n key of a gallery name (custom galleries of other applications share one label). */
export function galleryLabelKey(gallery: string): string {
  const known: readonly string[] = [...BLOCK_GALLERIES, 'pgNumT', 'pgNumB', 'pgNumMargins'];
  return known.includes(gallery) ? `blocks.galleries.${gallery}` : 'blocks.galleries.other';
}

/** Name suggested for a new block: the first words of the selection. */
export function suggestedBlockName(text: string): string {
  const line = text.trim().split(/[\r\n]/)[0] ?? '';
  // A block name holds no comma (§17.12.13 name).
  const words = line.replace(/,/g, ' ').split(/\s+/).filter(Boolean);
  return words.slice(0, 4).join(' ').slice(0, 32);
}

/** Preview pictures by block (key and content summary), kept while the editor lives. */
const previewCache = new Map<string, string>();
const cacheKey = (b: BlockInfo) => `${b.key}|${b.name}|${b.text}`;

/** Drop the cached previews (after blocks were changed or another document opened). */
export function clearBlockPreviews(): void {
  previewCache.clear();
}

/** Picture of a block drawn by the engine (`buildingBlockPreview`); its text until it arrives. */
export function BlockPreview({ block, query }: { block: BlockInfo; query: Run }) {
  const { t } = useTranslation();
  const id = cacheKey(block);
  const blockKey = block.key;
  // The picture fetched for this block; the cache answers at once when it has it.
  const [loaded, setLoaded] = useState<{ id: string; png: string } | null>(null);
  useEffect(() => {
    if (previewCache.has(id)) return;
    let live = true;
    void query({ cmd: 'buildingBlockPreview', key: blockKey }).then((r) => {
      const p = r?.blocks?.preview;
      if (!p) return;
      previewCache.set(id, p);
      if (live) setLoaded({ id, png: p });
    });
    return () => {
      live = false;
    };
  }, [id, blockKey, query]);
  const png = previewCache.get(id) ?? (loaded?.id === id ? loaded.png : null);
  return png ? (
    <img
      className={own.preview}
      data-testid="block-preview"
      alt=""
      src={`data:image/png;base64,${png}`}
    />
  ) : (
    <span className={own.previewText}>{block.text || blockLabel(block, t)}</span>
  );
}

/** The blocks of the engine (`buildingBlocks`); `null` while loading. */
export function useBlocks(query: Run): [BlockInfo[] | null, () => void] {
  const language = useTranslation().i18n.language;
  const [list, setList] = useState<BlockInfo[] | null>(null);
  const reload = useCallback(() => {
    void query({ cmd: 'buildingBlocks', language }).then((r) => setList(r?.blocks?.list ?? []));
  }, [query, language]);
  useEffect(reload, [reload]);
  return [list, reload];
}

/** Blocks of one ribbon gallery grouped by category; a click inserts the block. */
export function BlockGallery({
  group,
  galleries,
  quiet = false,
  query,
  onPick,
}: {
  group: BlockGalleryGroup;
  /** Only the blocks of these galleries of the group (§17.18.15 `ST_DocPartGallery`). */
  galleries?: readonly string[];
  /** Nothing instead of the message when there is no block. */
  quiet?: boolean;
  query: Run;
  onPick: (block: BlockInfo) => void;
}) {
  const { t } = useTranslation();
  const [list] = useBlocks(query);
  if (!list) return <div className={styles.hint}>…</div>;
  const blocks = blocksOfGroup(list, group).filter(
    (b) => !galleries || galleries.includes(b.gallery),
  );
  if (blocks.length === 0)
    return quiet ? null : (
      <div className={styles.hint} data-testid="blocks-empty">
        {t('blocks.menu.empty')}
      </div>
    );
  const categories = [...new Set(blocks.map((b) => categoryLabel(b, t)))];
  return (
    <div className={own.gallery} data-testid={`block-gallery-${group}`}>
      {categories.map((c) => (
        <section key={c}>
          {categories.length > 1 && <h4 className={own.category}>{c}</h4>}
          {blocks
            .filter((b) => categoryLabel(b, t) === c)
            .map((b) => (
              <button
                key={b.key}
                type="button"
                role="menuitem"
                className={own.item}
                data-block={b.name}
                data-store={b.store}
                title={blockDescription(b, t) || blockLabel(b, t)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => onPick(b)}
              >
                <BlockPreview block={b} query={query} />
                <span className={own.itemName}>{blockLabel(b, t)}</span>
              </button>
            ))}
        </section>
      ))}
    </div>
  );
}

/** Commands "Save Selection to … Gallery" and their gallery (§17.18.15 `ST_DocPartGallery`). */
export const SAVE_COMMANDS: Readonly<Record<string, string>> = {
  'insert.saveHeader': 'hdrs',
  'insert.saveFooter': 'ftrs',
  'insert.saveCoverPage': 'coverPg',
  'insert.saveTextBox': 'txtBox',
  'insert.saveAutoText': 'autoTxt',
  'references.saveToc': 'tblOfContents',
  'references.saveBibliography': 'bib',
  'design.saveWatermark': 'watermarks',
};

/** Something is selected that can be kept as a block: text or an object, not in a note. */
export function canSaveBlock(s: Pick<EditorState, 'doc' | 'edit'>): boolean {
  const sel = s.edit?.selection;
  const kind = s.edit?.story?.kind;
  return (
    !!s.doc &&
    kind !== 'footnote' &&
    kind !== 'endnote' &&
    !!sel &&
    (sel.anchor.p !== sel.focus.p || sel.anchor.o !== sel.focus.o)
  );
}

/** How a new block of `gallery` goes in unless told otherwise. */
const behaviorOf = (gallery: string): BlockBehavior =>
  gallery === 'coverPg' ? 'pg' : gallery === 'tblOfContents' || gallery === 'bib' ? 'p' : 'content';

/** The person's own blocks of a gallery, under a menu of designs; nothing when there are none. */
export function SavedBlocks({
  group,
  query,
  run,
  close,
}: {
  group: BlockGalleryGroup;
  query: Run;
  run: Run;
  close: () => void;
}) {
  return (
    <BlockGallery
      group={group}
      quiet
      query={query}
      onPick={(b) => {
        close();
        insertBlock(b, undefined, run);
      }}
    />
  );
}

/** Properties of the document Quick Parts offers, with the field that shows each (§17.16.5). */
export const DOCUMENT_PROPERTIES: readonly (readonly [EditableDocProperty, string])[] = [
  ['author', 'AUTHOR'],
  ['category', 'DOCPROPERTY Category'],
  ['comments', 'COMMENTS'],
  ['company', 'DOCPROPERTY Company'],
  ['keywords', 'KEYWORDS'],
  ['manager', 'DOCPROPERTY Manager'],
  ['status', 'DOCPROPERTY Status'],
  ['subject', 'SUBJECT'],
  ['title', 'TITLE'],
];

/** Quick Parts › Document Property: opens in the menu; a choice puts the field in. */
export function DocumentPropertyMenu({ run, close }: { run: Run; close: () => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <div className={own.actions}>
      <button
        type="button"
        role="menuitem"
        aria-expanded={open}
        aria-controls={id}
        data-testid="document-property"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setOpen(!open)}
      >
        {t('blocks.menu.documentProperty')} {open ? '▾' : '▸'}
      </button>
      <div id={id} role="group" aria-label={t('blocks.menu.documentProperty')} hidden={!open}>
        {DOCUMENT_PROPERTIES.map(([name, instr]) => (
          <button
            key={name}
            type="button"
            role="menuitem"
            data-property={name}
            className={own.nested}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              close();
              void run({ cmd: 'insertField', instr });
            }}
          >
            {t(`backstage.props.${name}`)}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Inserts block `b`; as in word processors the caret then goes to the header or footer it is in. */
export function insertBlock(b: BlockInfo, page: number | undefined, run: Run): void {
  const top = ['hdrs', 'custHdrs', 'pgNumT', 'custPgNumT', 'pgNumMargins'].includes(b.gallery);
  const bottom = ['ftrs', 'custFtrs', 'pgNumB', 'custPgNumB'].includes(b.gallery);
  void run({ cmd: 'insertBuildingBlock', key: b.key, page }).then((r) => {
    if (r && !r.error && page !== undefined && (top || bottom))
      return run({ cmd: 'editHeaderFooter', page, header: top });
  });
}

export interface BlockMenuAction {
  /** Command id (`data-command`). */
  id: string;
  label: string;
  disabled?: boolean;
  onSelect: () => void;
}

export function MenuActions({ actions, close }: { actions: BlockMenuAction[]; close: () => void }) {
  return (
    <div className={own.actions}>
      {actions.map((a) => (
        <button
          key={a.id}
          type="button"
          role="menuitem"
          data-command={a.id}
          disabled={a.disabled}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            close();
            a.onSelect();
          }}
        >
          {a.label}
        </button>
      ))}
    </div>
  );
}

/**
 * Gallery dropdown of the ribbon: the blocks of `groups` (each under its heading when
 * there are several), then `actions` (edit header, save selection, organizer …).
 */
export function BlockGalleryMenu({
  groups,
  label,
  icon,
  testId,
  disabled,
  run,
  query,
  page,
  actions,
  properties = false,
  iconOnly = false,
}: {
  groups: BlockGalleryGroup[];
  label: string;
  icon: ReactNode;
  testId: string;
  disabled: boolean;
  run: Run;
  query: Run;
  /** Page whose header / footer a header, footer or page number block replaces. */
  page: number;
  actions: BlockMenuAction[];
  /** Offers the properties of the document too. */
  properties?: boolean;
  /** Icon and arrow only (a small button of the Text group); the name stays the tooltip. */
  iconOnly?: boolean;
}) {
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId={testId}
      trigger={
        <>
          {icon}
          {!iconOnly && <span className={own.triggerLabel}>{label}</span>}
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <BlockGalleryPanel
          groups={groups}
          run={run}
          query={query}
          page={page}
          actions={actions}
          properties={properties}
          close={close}
        />
      )}
    </Popover>
  );
}

/** What {@link BlockGalleryMenu} opens, for the buttons of the ribbon with a menu of their own. */
export function BlockGalleryPanel({
  groups,
  run,
  query,
  page,
  actions,
  properties = false,
  close,
}: {
  groups: BlockGalleryGroup[];
  run: Run;
  query: Run;
  page: number;
  actions: BlockMenuAction[];
  properties?: boolean;
  close: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={`${styles.menu} ${own.menu}`} role="menu">
      {groups.map((g) => (
        <div key={g}>
          {groups.length > 1 && <h3 className={own.group}>{t(`blocks.groups.${g}`)}</h3>}
          <BlockGallery
            group={g}
            query={query}
            onPick={(b) => {
              close();
              insertBlock(b, page, run);
            }}
          />
        </div>
      ))}
      {properties && <DocumentPropertyMenu run={run} close={close} />}
      <MenuActions actions={actions} close={close} />
    </div>
  );
}

/** Fields of a block's properties (save dialog, Organizer). */
function SpecFields({
  spec,
  onChange,
  categories,
}: {
  spec: BlockSpec;
  onChange: (s: BlockSpec) => void;
  categories: string[];
}) {
  const { t } = useTranslation();
  const galleries: string[] = [...BLOCK_GALLERIES];
  if (!galleries.includes(spec.gallery)) galleries.push(spec.gallery);
  return (
    <>
      <label className={styles.field}>
        <span>{t('blocks.fields.name')}</span>
        <input
          data-testid="block-name"
          value={spec.name}
          maxLength={255}
          autoFocus
          onChange={(e) => onChange({ ...spec, name: e.target.value })}
        />
      </label>
      <label className={styles.field}>
        <span>{t('blocks.fields.gallery')}</span>
        <select
          data-testid="block-gallery"
          value={spec.gallery}
          onChange={(e) => onChange({ ...spec, gallery: e.target.value })}
        >
          {galleries.map((g) => (
            <option key={g} value={g}>
              {t(galleryLabelKey(g))}
            </option>
          ))}
        </select>
      </label>
      <label className={styles.field}>
        <span>{t('blocks.fields.category')}</span>
        <input
          data-testid="block-category"
          list="bo-block-categories"
          value={spec.category}
          onChange={(e) => onChange({ ...spec, category: e.target.value })}
        />
        <datalist id="bo-block-categories">
          {categories.map((c) => (
            <option key={c} value={c} />
          ))}
        </datalist>
      </label>
      <label className={styles.field}>
        <span>{t('blocks.fields.description')}</span>
        <input
          data-testid="block-description"
          value={spec.description}
          onChange={(e) => onChange({ ...spec, description: e.target.value })}
        />
      </label>
      <label className={styles.field}>
        <span>{t('blocks.fields.behavior')}</span>
        <select
          data-testid="block-behavior"
          value={spec.behavior}
          onChange={(e) => onChange({ ...spec, behavior: e.target.value as BlockBehavior })}
        >
          {BEHAVIORS.map((b) => (
            <option key={b} value={b}>
              {t(`blocks.behaviors.${b}`)}
            </option>
          ))}
        </select>
      </label>
    </>
  );
}

const validName = (name: string) => name.trim() !== '' && !name.includes(',');

/** "Save selection as building block": name, gallery, category, description, behaviour, where. */
export function SaveBlockDialog({
  run,
  query,
  gallery = 'autoTxt',
  onClose,
}: {
  run: Run;
  query: Run;
  /** The gallery offered first. */
  gallery?: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [spec, setSpec] = useState<BlockSpec>({
    name: '',
    gallery,
    category: '',
    description: '',
    behavior: behaviorOf(gallery),
  });
  const [store, setStore] = useState<'document' | 'user'>('user');
  const [error, setError] = useState<string | null>(null);
  const [list] = useBlocks(query);
  // The first words of the selection name the block until the user types a name.
  useEffect(() => {
    void query({ cmd: 'copy' }).then((r) => {
      const name = suggestedBlockName(r?.clip?.text ?? '');
      if (name) setSpec((s) => (s.name ? s : { ...s, name }));
    });
  }, [query]);
  const categories = [...new Set((list ?? []).map((b) => b.category))].sort();
  const save = async () => {
    const r = await run({
      cmd: 'saveBuildingBlock',
      spec: { ...spec, name: spec.name.trim() },
      store,
    });
    if (r?.error) {
      setError(r.error);
      return;
    }
    clearBlockPreviews();
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('blocks.save.title')}
      testId="save-block"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="save-block-ok"
            disabled={!validName(spec.name)}
            onClick={() => void save()}
          >
            {t('blocks.save.ok')}
          </button>
        </>
      }
    >
      <div onKeyDown={(e) => e.stopPropagation()}>
        <SpecFields spec={spec} onChange={setSpec} categories={categories} />
        <label className={styles.field}>
          <span>{t('blocks.fields.store')}</span>
          <select
            data-testid="block-store"
            value={store}
            onChange={(e) => setStore(e.target.value === 'document' ? 'document' : 'user')}
          >
            <option value="user">{t('blocks.stores.user')}</option>
            <option value="document">{t('blocks.stores.document')}</option>
          </select>
        </label>
        <p className={styles.hint}>{t('blocks.save.hint')}</p>
        {error && (
          <p className={styles.error} role="alert" data-testid="save-block-error">
            {t(blockErrorKey(error) ?? 'blocks.errors.failed')}
          </p>
        )}
      </div>
    </Dialog>
  );
}

const STORE_ORDER: Record<BlockStore, number> = { document: 0, user: 1, builtin: 2 };

/** Organizer: every block with its preview; edit properties, delete, insert. */
export function BlocksOrganizer({
  run,
  query,
  page,
  onClose,
}: {
  run: Run;
  query: Run;
  page: number;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [list, reload] = useBlocks(query);
  const [picked, setPicked] = useState<string | null>(null);
  const [editing, setEditing] = useState<BlockSpec | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tips, setTips] = useState(autoTextTipsOn);
  const blocks = [...(list ?? [])].sort(
    (a, b) =>
      a.gallery.localeCompare(b.gallery) ||
      STORE_ORDER[a.store] - STORE_ORDER[b.store] ||
      blockLabel(a, t).localeCompare(blockLabel(b, t)),
  );
  const current = blocks.find((b) => b.key === picked) ?? null;
  const readOnly = !current || current.store === 'builtin';
  const categories = [...new Set(blocks.map((b) => b.category))].sort();

  const change = async (c: EditCommand) => {
    const r = await run(c);
    setError(r?.error ?? null);
    if (r?.error) return false;
    clearBlockPreviews();
    setPicked(null);
    setEditing(null);
    reload();
    return true;
  };

  return (
    <Dialog
      open
      width={760}
      onOpenChange={(o) => !o && onClose()}
      title={t('blocks.organizer.title')}
      testId="blocks-organizer"
      footer={
        <>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="organizer-edit"
            disabled={readOnly}
            onClick={() =>
              current &&
              setEditing({
                name: current.name,
                gallery: current.gallery,
                category: current.category,
                description: current.description,
                behavior: current.behavior,
              })
            }
          >
            {t('blocks.organizer.edit')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="organizer-delete"
            disabled={readOnly}
            onClick={() => current && void change({ cmd: 'deleteBuildingBlock', key: current.key })}
          >
            {t('blocks.organizer.delete')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="organizer-insert"
            disabled={!current}
            onClick={() => {
              if (!current) return;
              onClose();
              void run({ cmd: 'insertBuildingBlock', key: current.key, page });
            }}
          >
            {t('blocks.organizer.insert')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="organizer-close"
            onClick={onClose}
          >
            {t('blocks.organizer.close')}
          </button>
        </>
      }
    >
      <div className={own.organizer} onKeyDown={(e) => e.stopPropagation()}>
        <div className={own.tableWrap}>
          <table className={own.table} data-testid="organizer-list">
            <thead>
              <tr>
                <th>{t('blocks.fields.name')}</th>
                <th>{t('blocks.fields.gallery')}</th>
                <th>{t('blocks.fields.category')}</th>
                <th>{t('blocks.fields.store')}</th>
              </tr>
            </thead>
            <tbody>
              {blocks.map((b) => (
                <tr
                  key={b.key}
                  data-block={b.name}
                  data-store={b.store}
                  aria-selected={b.key === picked}
                  className={b.key === picked ? own.picked : undefined}
                  onClick={() => {
                    setPicked(b.key);
                    setEditing(null);
                    setError(null);
                  }}
                >
                  <td>{blockLabel(b, t)}</td>
                  <td>{t(galleryLabelKey(b.gallery))}</td>
                  <td>{categoryLabel(b, t)}</td>
                  <td>{t(`blocks.stores.${b.store}`)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className={own.side}>
          {!current ? (
            <p className={styles.hint}>{t('blocks.organizer.pick')}</p>
          ) : editing ? (
            <div data-testid="organizer-form">
              <SpecFields spec={editing} onChange={setEditing} categories={categories} />
              <button
                type="button"
                className={styles.dialogPrimary}
                data-testid="organizer-apply"
                disabled={!validName(editing.name)}
                onClick={() =>
                  void change({
                    cmd: 'editBuildingBlock',
                    key: current.key,
                    spec: { ...editing, name: editing.name.trim() },
                  })
                }
              >
                {t('blocks.organizer.apply')}
              </button>
            </div>
          ) : (
            <>
              <div className={own.previewBox}>
                <BlockPreview block={current} query={query} />
              </div>
              <p className={own.detail}>
                <strong>{blockLabel(current, t)}</strong>
                <br />
                {blockDescription(current, t)}
              </p>
              <p className={styles.hint}>{t(`blocks.behaviors.${current.behavior}`)}</p>
              {current.store === 'builtin' && (
                <p className={styles.hint}>{t('blocks.organizer.builtin')}</p>
              )}
            </>
          )}
          <label className={own.tips}>
            <input
              type="checkbox"
              data-testid="organizer-tips"
              checked={tips}
              onChange={(e) => {
                setAutoTextTips(e.target.checked);
                setTips(e.target.checked);
              }}
            />
            {t('blocks.organizer.tips')}
          </label>
          {error && (
            <p className={styles.error} role="alert" data-testid="organizer-error">
              {t(blockErrorKey(error) ?? 'blocks.errors.failed')}
            </p>
          )}
        </div>
      </div>
    </Dialog>
  );
}
