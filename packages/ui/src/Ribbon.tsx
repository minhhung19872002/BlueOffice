import * as Tabs from '@radix-ui/react-tabs';
import * as Tooltip from '@radix-ui/react-tooltip';
import { ChevronDown, ChevronUp, PanelTopClose, Rows2, Rows3 } from 'lucide-react';
import {
  createContext,
  Fragment,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from 'react';
import { useDensity } from './density';
import { hasIcon, Icon } from './icons';
import { FoldedGroupContext, Popover } from './Popover';
import styles from './Ribbon.module.css';
import {
  breakName,
  estimateWidths,
  planRibbonLayout,
  samePlan,
  type CollapseLevel,
  type GroupWidths,
  type RibbonLayoutPlan,
} from './ribbonLayout';
import {
  arrangeTabs,
  decideActiveTab,
  EMPTY_TRACKER,
  RIBBON_CONTEXTS,
  type ContextTracker,
  type RibbonContext,
} from './ribbonContext';
import {
  setRibbonPrefs,
  toggleRibbonAutoHide,
  toggleRibbonCollapsed,
  useRibbonPrefs,
} from './ribbonMode';
import { KeyTipsLayer } from './KeyTipsLayer';
import { ContextMenu, type MenuLine } from './ContextMenu';
import { applyRibbonCustomization, type RibbonCustomization } from './ribbonCustomize';

export interface RibbonItem {
  /** Command id from the command registry (e.g. `file.open`). */
  id: string;
  label: string;
  icon?: ReactNode;
  enabled?: boolean;
  checked?: boolean;
  size?: 'large' | 'small';
  tooltip?: string;
  shortcut?: string;
  onSelect: () => void;
  /** Custom control (combobox, colour picker…) shown instead of a button. */
  render?: ReactNode;
  /** Control of the simplified (single-row) ribbon in place of `render` (e.g. a style box
   * instead of the style gallery). */
  simplifiedRender?: ReactNode;
  /**
   * Row of a two-row group (1 = top, 2 = bottom): a group whose items set it is laid out as
   * those two rows (e.g. font name, size on top; bold, italic … below), as wide as its
   * longest row. A third row holds what a compact group moves out of the second.
   */
  row?: 1 | 2 | 3;
  /** Row of the item while the group is compact (e.g. the decimal buttons under the others). */
  compactRow?: 1 | 2 | 3;
  /** Compact level: place in its row, after the items with a lower number (default 0). */
  compactOrder?: number;
  /**
   * In a compact group with `compactNamed`: large as before, without its name, or without it
   * in a narrow ribbon only.
   */
  compactAs?: 'large' | 'icon' | 'narrowIcon';
  /**
   * A small button that shows its name beside the icon while the group has room (e.g.
   * Insert Endnote, Line Numbers); hidden with the other labels when the group compacts.
   */
  labelled?: boolean;
  /**
   * A large split button: the icon runs the command, the name below opens these commands
   * (e.g. Paste ▾ with Paste Special…), as desktop word processors split their large buttons.
   */
  menu?: RibbonItem[];
  /** The whole button opens its menu (Shapes ▾, Arrange ▾) instead of running a command. */
  menuOnly?: boolean;
  /** A large split button keeps the arrow of its menu when its group shrinks to icons. */
  compactMenu?: boolean;
  /** Draws a menu arrow: the item's own command opens a panel of the editor (Cell Styles ▾). */
  opensPanel?: boolean;
  /** A gallery shown instead of the `menu` list; called while the menu opens. */
  menuContent?: (close: () => void) => ReactNode;
  /** Title above this command in its menu (e.g. Order objects). */
  menuHeading?: string;
  /** More under the name in a menu: what the command does, or its measures (lines, tabs). */
  description?: string;
  /** A picture of the choice in a menu, in place of the small icon. */
  picture?: ReactNode;
  /** A line above this command in its menu: a new group starts. */
  menuSeparator?: boolean;
  /** Icon of the set to draw instead of the command's own (`Icon` name). */
  iconName?: string;
  /** A small named button drawn as a check box (Ruler, Gridlines), `checked` its state. */
  checkbox?: boolean;
  /** Beside a two-row group: in a column of small buttons after the rows. */
  aside?: boolean;
  /**
   * Kept in the simplified (single-row) ribbon. When no item of a group sets it, the first
   * {@link SIMPLIFIED_COUNT} items are kept; the others move into the group's "…" menu.
   */
  simplified?: boolean;
}

export interface RibbonGroup {
  id: string;
  label: string;
  items: RibbonItem[];
  /** Icon of the folded group (default: that of its first item with one). */
  iconName?: string;
  /** Small button next to the group name opening the group's pane or dialog. */
  launcher?: RibbonLauncher;
  /** Controls stacked one per row (e.g. Header / Footer / Page Number), as narrow as the widest. */
  stacked?: boolean;
  /** Small buttons between large ones stack in columns of up to three (full level). */
  smallColumns?: boolean;
  /** Small fields and named buttons only, yet three rows high (Timing groups). */
  threeRows?: boolean;
  /** Compact level: icons in columns of up to three instead of two rows. */
  compactColumns?: boolean;
  /** Compact level: every button small with its name, in columns of up to three. */
  compactNamed?: boolean;
  /** Compact level: large buttons stay as they are, only the names of the small ones go. */
  keepLarge?: boolean;
  /** Hides its labels before the other groups do (default: from the right). */
  compactFirst?: boolean;
  /** Folds into one button before the other groups hide their labels. */
  collapseFirst?: boolean;
  /** Folded while the ribbon is narrower than this (CSS px), whatever room there is. */
  collapseBelow?: number;
  /**
   * Takes the room the other groups leave, in steps of `step` px: a control of the group asks
   * {@link useRibbonGrowth} how many, and tells the px it used in `data-ribbon-grown`.
   */
  grow?: { step: number; max: number };
  /** With `grow`: the small buttons show their names once the group has grown. */
  namesGrow?: boolean;
}

const GrowthContext = createContext(0);

/** Steps (`RibbonGroup.grow`) a control may be wider than its least width. */
export function useRibbonGrowth(): number {
  return useContext(GrowthContext);
}

/** Nothing of the group can be used now (no document): its folded button is greyed too. */
function allDisabled(g: RibbonGroup): boolean {
  return (
    g.items.length > 0 &&
    g.items.every(
      (i) =>
        i.enabled === false &&
        !i.render &&
        !i.menuContent &&
        !i.menu?.some((m) => m.enabled !== false),
    ) &&
    (!g.launcher || g.launcher.enabled === false)
  );
}

export interface RibbonLauncher {
  /** Command id (e.g. `edit.clipboardPanel`). */
  id: string;
  /** Accessible name and tooltip. */
  label: string;
  onSelect: () => void;
  /** Left out: usable. */
  enabled?: boolean;
}

function LauncherButton({ launcher, onDone }: { launcher: RibbonLauncher; onDone?: () => void }) {
  return (
    <button
      type="button"
      className={styles.launcher}
      data-command={launcher.id}
      data-launcher="true"
      aria-label={launcher.label}
      aria-disabled={launcher.enabled === false}
      title={launcher.label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        if (launcher.enabled === false) return;
        launcher.onSelect();
        onDone?.();
      }}
    >
      <span aria-hidden="true">⤡</span>
    </button>
  );
}

export interface RibbonTab {
  id: string;
  label: string;
  groups: RibbonGroup[];
  /**
   * Contextual tab (CORE-UI-001): shown only while such an object is selected, grouped after
   * the regular tabs under the context's header label, and activated when it appears.
   */
  context?: RibbonContext;
  /** Counts the objects drawn: a higher number activates the contextual tab again. */
  occasion?: number;
}

/** Ribbon strings (from i18n, see `ribbonLabels`). */
export interface RibbonLabels {
  /** Accessible name of the overflow ("more commands") button; the visible glyph is "…". */
  more?: string;
  /** Header label of each context ("Table tools"…). */
  contexts?: Partial<Record<RibbonContext, string>>;
  /** Toggle button of the simplified (single-row) ribbon; shown when set. */
  simplified?: string;
  /** Collapse / expand button (Ctrl+F1); shown when both are set. */
  collapse?: string;
  expand?: string;
  /** Auto-hide toggle (UI-RIBBON-003); shown when set. */
  autoHide?: string;
  /** The thin bar of the auto-hidden ribbon: click it to show the ribbon. */
  showRibbon?: string;
}

export interface RibbonProps {
  tabs: RibbonTab[];
  value?: string;
  onValueChange?: (tab: string) => void;
  /**
   * A box of the ribbon the mouse left (a tab was clicked, a list entry chosen) gave up the
   * keyboard: put it back in the document.
   */
  onFocusReleased?: () => void;
  /** Content shown at the right of the tab strip (e.g. host Share/Close buttons). */
  trailing?: ReactNode;
  /** Accessible name of the overflow ("more commands") button; the visible glyph is "…". */
  moreLabel?: string;
  labels?: RibbonLabels;
  /** Forces the simplified / full layout (default: the remembered preference). */
  simplified?: boolean;
  /**
   * Contexts whose first tab is activated when they appear (default: all). Editors leave out
   * the ones the caret moves through while typing (table cells), which then only show.
   */
  autoActivate?: readonly RibbonContext[];
  /**
   * The File button at the start of the tab strip (CORE-UI-002): opens the full-window
   * File screen (`Backstage`) instead of a ribbon tab.
   */
  fileMenu?: RibbonFileMenu;
  /** Alt / F10 KeyTips (CORE-UI-004); on by default. */
  keyTips?: boolean;
  /** KeyTip codes by id (`tab:<id>`, `file`, command ids) replacing the derived ones. */
  keyTipOverrides?: Readonly<Record<string, string>>;
  /**
   * The user's customisation (CORE-UI-005), applied over `tabs` (contextual tabs unchanged);
   * `resolveItem` supplies commands of custom groups that no ribbon tab has.
   */
  customization?: RibbonCustomization | null;
  resolveItem?: (id: string) => RibbonItem | undefined;
  /** Right-click menu of the ribbon (customise ribbon / Quick Access Toolbar). */
  customizeMenu?: RibbonCustomizeMenu;
}

export interface RibbonCustomizeMenu {
  labels: {
    /** Accessible name of the menu. */
    menu: string;
    customizeRibbon: string;
    customizeQat: string;
    addToQat: string;
    removeFromQat: string;
  };
  onCustomizeRibbon: () => void;
  onCustomizeQat: () => void;
  /** The command is on the Quick Access Toolbar. */
  inQat: (id: string) => boolean;
  onToggleQat: (id: string) => void;
}

export interface RibbonFileMenu {
  label: string;
  onOpen: () => void;
  /** The File screen is shown. */
  open?: boolean;
}

/** Commands per group kept in the simplified ribbon when no item is flagged `simplified`. */
export const SIMPLIFIED_COUNT = 3;

/** The items of a group shown in the simplified ribbon row, and the ones moved into "…". */
export function simplifiedItems(group: RibbonGroup): { shown: RibbonItem[]; rest: RibbonItem[] } {
  const flagged = group.items.some((i) => i.simplified);
  const keep = (i: RibbonItem, n: number) => (flagged ? !!i.simplified : n < SIMPLIFIED_COUNT);
  const shown: RibbonItem[] = [];
  const rest: RibbonItem[] = [];
  group.items.forEach((i, n) => (keep(i, n) ? shown : rest).push(i));
  return { shown, rest };
}

type ButtonMode = 'normal' | 'iconOnly' | 'menu';

/** The box of a check box command. */
function CheckMark({ on }: { on: boolean }) {
  return (
    <svg
      className="bo-icon"
      width={16}
      height={16}
      viewBox="0 0 16 16"
      fill="none"
      aria-hidden="true"
    >
      <rect x="1.5" y="1.5" width="13" height="13" fill="var(--bo-surface)" stroke="currentColor" />
      {on && <path d="M4 8.2l2.7 2.7L12 5.4" stroke="currentColor" strokeWidth="1.6" />}
    </svg>
  );
}

/**
 * The item's icon: the BlueOffice icon of its command id (UI-ICONS-002: one look for every
 * ribbon), else the one it brings — 32px on large buttons as desktop word processors (fits the
 * 66px row with a two-line label), 20px elsewhere.
 */
function itemIcon(item: RibbonItem, iconOnly = false): ReactNode {
  if (item.checkbox) return <CheckMark on={!!item.checked} />;
  const name = item.iconName ?? item.id;
  if (hasIcon(name)) {
    return <Icon name={name} size={item.size === 'small' || iconOnly ? 20 : 32} />;
  }
  return item.icon;
}

/**
 * The name of a large button and the arrow of its menu. A name of two or more words carries a
 * line break ({@link breakName}) that only the desktop look draws: there the arrow ends the
 * second line, as in desktop word processors; elsewhere it is a space, the arrow below.
 */
function LargeName({ label, arrow }: { label: string; arrow?: boolean }) {
  const text = breakName(label, arrow);
  const mark = arrow && <ChevronDown size={12} className={styles.nameArrow} aria-hidden />;
  if (text === label) {
    return (
      <>
        <span>{label}</span>
        {mark}
      </>
    );
  }
  return (
    <span className={styles.twoLineName}>
      {text}
      {mark}
    </span>
  );
}

function RibbonButton({
  item,
  mode = 'normal',
  onDone,
}: {
  item: RibbonItem;
  mode?: ButtonMode;
  onDone?: () => void;
}) {
  const hint = useId();
  const disabled = item.enabled === false;
  const icon = itemIcon(item, mode === 'iconOnly');
  const drops = item.menuOnly || item.size === 'small' || (mode === 'iconOnly' && item.compactMenu);
  if (mode !== 'menu' && hasMenu(item) && drops) {
    return <DropButton item={item} icon={icon} compact={mode === 'iconOnly'} onDone={onDone} />;
  }
  // Compact groups, and small buttons that bring their own icon, show only the icon; the label
  // stays for screen readers and tests, and moves into the tooltip. A small button whose icon
  // comes from the icon set keeps its visible label.
  const hideLabel =
    mode !== 'menu' &&
    Boolean(icon) &&
    ((mode === 'iconOnly' && !item.checkbox) ||
      (item.size === 'small' && Boolean(item.icon) && !item.labelled));
  const sizeClass = mode === 'menu' ? styles.menuItem : item.size === 'small' ? styles.small : '';
  if (mode === 'normal' && item.size !== 'small' && hasMenu(item)) {
    return <SplitButton item={item} icon={icon} onDone={onDone} />;
  }
  const large = mode === 'normal' && item.size !== 'small';
  const described = mode === 'menu' && !!item.description;
  const button = (
    <button
      type="button"
      className={`${styles.button} ${sizeClass}`}
      data-command={item.id}
      // The drawn name may hold a line break.
      aria-label={large || described ? item.label : undefined}
      aria-describedby={described ? hint : undefined}
      data-checkbox={item.checkbox ? '' : undefined}
      aria-disabled={disabled}
      aria-pressed={item.checked ?? undefined}
      aria-haspopup={item.opensPanel ? 'menu' : undefined}
      aria-keyshortcuts={item.shortcut}
      // Keep keyboard focus in the document (caret, IME) when clicking the ribbon.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        if (disabled) return;
        item.onSelect();
        onDone?.();
      }}
    >
      {mode === 'menu' && item.picture ? (
        <span className={styles.menuPicture}>{item.picture}</span>
      ) : (
        icon && <span className={styles.icon}>{icon}</span>
      )}
      {large ? (
        <LargeName label={item.label} arrow={item.opensPanel} />
      ) : (
        <span className={hideLabel ? styles.srOnly : undefined}>
          {item.label}
          {mode === 'menu' && item.description && (
            <span id={hint} className={styles.menuHint}>
              {item.description}
            </span>
          )}
        </span>
      )}
      {item.opensPanel && mode !== 'menu' && !large && (
        <ChevronDown size={12} className={styles.dropArrow} aria-hidden />
      )}
    </button>
  );
  const tip = [hideLabel ? item.label : '', item.tooltip, item.shortcut]
    .filter(Boolean)
    .join(' · ');
  if (!tip || mode === 'menu') return button;
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{button}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content className={styles.tooltip} sideOffset={4}>
          {tip}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

const hasMenu = (i: RibbonItem) => Boolean(i.menuContent ?? i.menu?.length);

/** The panel of a button's menu: its gallery, or its commands one per row. */
function menuPanel(item: RibbonItem, close: () => void, onDone?: () => void): ReactNode {
  const done = () => {
    close();
    onDone?.();
  };
  if (item.menuContent) return item.menuContent(done);
  return (
    <div className={`${styles.menu} ${styles.menuList}`} role="group" aria-label={item.label}>
      {(item.menu ?? []).map((m) => (
        <Fragment key={m.id}>
          {m.menuSeparator && <div className={styles.menuSeparator} aria-hidden="true" />}
          {m.menuHeading && (
            <div className={styles.menuHeading} role="presentation">
              {m.menuHeading}
            </div>
          )}
          <RibbonButton item={m} mode="menu" onDone={done} />
        </Fragment>
      ))}
    </div>
  );
}

/**
 * A button with a menu other than the large split one: the whole button opens it (`menuOnly`,
 * large or small), or a small button runs its command and the arrow beside it opens the menu.
 */
function DropButton({
  item,
  icon,
  compact,
  onDone,
}: {
  item: RibbonItem;
  icon: ReactNode;
  compact: boolean;
  onDone?: () => void;
}) {
  const small = compact || item.size === 'small';
  const named = !compact && (!small || !!item.labelled || !icon);
  const arrow = <ChevronDown size={12} aria-hidden />;
  if (!item.menuOnly) {
    // Without its menu: the plain button of the command.
    const plain: RibbonItem = { ...item, menu: undefined, menuContent: undefined };
    return (
      <div className={styles.smallSplit} data-split={item.id}>
        <RibbonButton item={plain} mode={compact ? 'iconOnly' : 'normal'} onDone={onDone} />
        <Popover
          label={item.label}
          testId={`${item.id}-menu`}
          menuId={item.id}
          className={styles.smallArrow}
          disabled={item.enabled === false && !item.menu?.some((m) => m.enabled !== false)}
          trigger={arrow}
        >
          {(close) => menuPanel(item, close, onDone)}
        </Popover>
      </div>
    );
  }
  return (
    <Popover
      label={item.label}
      testId={`${item.id}-menu`}
      menuId={item.id}
      disabled={item.enabled === false}
      className={`${styles.button} ${small ? styles.small : styles.dropLarge}`}
      trigger={
        <>
          {icon && <span className={styles.icon}>{icon}</span>}
          {named && !small ? (
            <LargeName label={item.label} arrow />
          ) : (
            <>
              {named && <span>{item.label}</span>}
              {arrow}
            </>
          )}
        </>
      }
    >
      {(close) => menuPanel(item, close, onDone)}
    </Popover>
  );
}

/** A large split button: the icon half runs the command, the name half opens its menu. */
function SplitButton({
  item,
  icon,
  onDone,
}: {
  item: RibbonItem;
  icon: ReactNode;
  onDone?: () => void;
}) {
  const disabled = item.enabled === false;
  const tip = [item.label, item.tooltip, item.shortcut].filter(Boolean).join(' · ');
  return (
    <div className={styles.split} data-split={item.id}>
      <Tooltip.Root>
        <Tooltip.Trigger asChild>
          <button
            type="button"
            className={`${styles.button} ${styles.splitTop}`}
            data-command={item.id}
            aria-label={item.label}
            aria-disabled={disabled}
            aria-pressed={item.checked ?? undefined}
            aria-keyshortcuts={item.shortcut}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              if (disabled) return;
              item.onSelect();
              onDone?.();
            }}
          >
            {icon && <span className={styles.icon}>{icon}</span>}
          </button>
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content className={styles.tooltip} sideOffset={4}>
            {tip}
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      <Popover
        label={item.label}
        testId={`${item.id}-menu`}
        menuId={item.id}
        className={styles.splitBottom}
        disabled={
          disabled &&
          !item.menuContent &&
          !!item.menu?.length &&
          item.menu.every((m) => m.enabled === false)
        }
        trigger={<LargeName label={item.label} arrow />}
      >
        {(close) => menuPanel(item, close, onDone)}
      </Popover>
    </div>
  );
}

function itemsClass(g: RibbonGroup): string {
  if (g.stacked) return styles.stackedRows ?? '';
  if (g.threeRows) return '';
  if (g.items.some((i) => i.row)) return styles.twoRows ?? '';
  // A custom control with a size (an icon-only dropdown, a large dropdown button) sits with
  // the group's buttons and small-button columns.
  if (g.items.some((i) => i.render && !i.size))
    return `${styles.mixed ?? ''} ${g.grow ? (styles.growing ?? '') : ''}`.trim();
  if (g.items.length > 3 && g.items.every((i) => i.size === 'small')) return styles.compact ?? '';
  return '';
}

/** The commands of a group as a vertical menu (collapsed group and overflow menu). */
function GroupMenu({ group, close }: { group: RibbonGroup; close: () => void }) {
  return (
    <div className={styles.menu} role="group" aria-label={group.label}>
      {group.items.map((i) =>
        i.render ? (
          <div key={i.id} className={styles.control} data-control={i.id}>
            <FoldedGroupContext.Provider value={close}>{i.render}</FoldedGroupContext.Provider>
          </div>
        ) : i.menuContent ? (
          <DropButton
            key={i.id}
            item={{ ...i, size: 'small', labelled: true }}
            icon={itemIcon(i, true)}
            compact={false}
            onDone={close}
          />
        ) : (
          <Fragment key={i.id}>
            {!i.menuOnly && <RibbonButton item={i} mode="menu" onDone={close} />}
            {i.menuOnly && (
              <div className={styles.menuHeading} role="presentation">
                {i.label}
              </div>
            )}
            {(i.menu ?? [])
              .filter((m) => m.id !== i.id)
              .map((m) => (
                <RibbonButton key={m.id} item={m} mode="menu" onDone={close} />
              ))}
          </Fragment>
        ),
      )}
      {group.launcher && (
        <RibbonButton
          item={{
            id: group.launcher.id,
            label: group.launcher.label,
            onSelect: group.launcher.onSelect,
            enabled: group.launcher.enabled,
          }}
          mode="menu"
          onDone={close}
        />
      )}
    </div>
  );
}

/** Ribbons at least this wide keep the names of `narrowIcon` items (CSS px). */
const NAMES_FROM = 900;

function RibbonGroupView({
  group,
  level,
  wide = false,
}: {
  group: RibbonGroup;
  level: CollapseLevel;
  /** The ribbon has room for the names of `narrowIcon` items. */
  wide?: boolean;
}) {
  const growth = useContext(GrowthContext);
  if (level === 'collapsed') {
    const own = group.iconName ? [{ id: group.id, label: '', iconName: group.iconName }] : [];
    const icon = [...own, ...group.items]
      // One size for every folded group.
      .map((i) => itemIcon({ ...i, size: 'large' } as RibbonItem))
      .find(Boolean);
    return (
      <div
        className={`${styles.group} ${styles.collapsedGroup}`}
        role="group"
        aria-label={group.label}
        data-group={group.id}
        data-level={level}
      >
        <Popover
          label={group.label}
          testId={`ribbon-group-${group.id}`}
          disabled={allDisabled(group)}
          className={styles.collapsedTrigger}
          trigger={
            <>
              {icon && <span className={styles.icon}>{icon}</span>}
              <span className={styles.collapsedLabel}>
                {group.label}
                <ChevronDown size={12} aria-hidden />
              </span>
            </>
          }
        >
          {(close) => <GroupMenu group={group} close={close} />}
        </Popover>
      </div>
    );
  }
  const kept = level === 'compact' && !!group.keepLarge;
  const named = level === 'compact' && !!group.compactNamed;
  const compact = level === 'compact' && !kept && !named;
  // The names of the small buttons wait for room.
  const short = level === 'full' && !!group.namesGrow && growth < 1;
  const levelOf = (i: RibbonItem): CollapseLevel => {
    if (named) {
      const bare = i.compactAs === 'icon' || (i.compactAs === 'narrowIcon' && !wide);
      return bare ? 'compact' : 'full';
    }
    if (short) return i.size === 'small' ? 'compact' : 'full';
    return kept && i.size !== 'small' ? 'full' : level;
  };
  const columns = compact
    ? !!group.compactColumns
    : named || (!!group.smallColumns && !itemsClass(group));
  // Icon columns of a compact group: every button small, whatever its full size (`labelled`
  // stacks them; compact buttons hide the name).
  const columnItems: RibbonItem[] =
    compact || named
      ? group.items.map((i) =>
          // A control as high as the group (three rows of its own) keeps a column for itself.
          (i.render && i.size === 'large') || (named && i.compactAs === 'large')
            ? i
            : { ...i, size: 'small', labelled: true },
        )
      : group.items;
  return (
    <div
      className={`${styles.group} ${compact ? styles.compactGroup : ''}`}
      role="group"
      aria-label={group.label}
      data-group={group.id}
      data-level={level}
    >
      <div
        data-ribbon-grown={
          group.namesGrow && level === 'full' ? growth * (group.grow?.step ?? 0) : undefined
        }
        className={[
          styles.groupItems,
          group.items.some((i) => i.aside) ? '' : itemsClass(group),
          // Compact level: three or more plain buttons stack in two rows of icons.
          compact && !columns && !itemsClass(group) && group.items.length > 2 ? styles.stacked : '',
        ]
          .filter(Boolean)
          .join(' ')}
      >
        {group.items.some((i) => i.aside)
          ? [
              <div key="rows" className={styles.twoRows}>
                {itemRows(
                  group.items.filter((i) => !i.aside),
                  level,
                )}
              </div>,
              <div key="aside" className={styles.smallColumn}>
                {group.items.filter((i) => i.aside).map((i) => groupItem(i, level))}
              </div>,
            ]
          : group.items.some((i) => i.row)
            ? itemRows(group.items, level)
            : columns
              ? withSmallColumns(columnItems).map((part) =>
                  Array.isArray(part) ? (
                    <div key={part[0]?.id} className={styles.smallColumn}>
                      {part.map((i) => groupItem(i, levelOf(i)))}
                    </div>
                  ) : (
                    groupItem(part, levelOf(part))
                  ),
                )
              : group.items.map((i) => groupItem(i, levelOf(i)))}
      </div>
      <div className={styles.groupLabel}>
        {group.label}
        {group.launcher && <LauncherButton launcher={group.launcher} />}
      </div>
    </div>
  );
}

/** The rows of a group whose items set `row`: two, and a third when something is in it. */
function itemRows(items: RibbonItem[], level: CollapseLevel) {
  const rowOf = (i: RibbonItem) => (level === 'compact' && i.compactRow) || i.row || 1;
  return ([1, 2, 3] as const)
    .filter((row) => row < 3 || items.some((i) => rowOf(i) === row))
    .map((row) => (
      <div key={row} className={styles.itemRow}>
        {items
          .filter((i) => rowOf(i) === row)
          .sort((a, b) => (level === 'compact' ? (a.compactOrder ?? 0) - (b.compactOrder ?? 0) : 0))
          .map((i) => groupItem(i, level))}
      </div>
    ));
}

/**
 * Runs of small buttons between large ones, split into columns of up to three (as desktop
 * word processors lay out e.g. Breaks / Line Numbers / Hyphenation beside Margins). A lone
 * small button stays as it is.
 */
function withSmallColumns(items: RibbonItem[]): (RibbonItem | RibbonItem[])[] {
  // A group of small icons only keeps its row; named ones stack (Find / Replace / Select).
  if (!items.some((i) => i.size !== 'small' || i.labelled)) return items;
  const out: (RibbonItem | RibbonItem[])[] = [];
  let run: RibbonItem[] = [];
  const flush = () => {
    for (let k = 0; k < run.length; k += 3) {
      const col = run.slice(k, k + 3);
      if (col.length === 1 && col[0]) out.push(col[0]);
      else out.push(col);
    }
    run = [];
  };
  for (const i of items) {
    if (i.size === 'small') run.push(i);
    else {
      flush();
      out.push(i);
    }
  }
  flush();
  return out;
}

function groupItem(i: RibbonItem, level: CollapseLevel) {
  return i.render ? (
    <div key={i.id} className={styles.control} data-control={i.id}>
      {i.render}
    </div>
  ) : (
    <RibbonButton key={i.id} item={i} mode={level === 'compact' ? 'iconOnly' : 'normal'} />
  );
}

/**
 * A group in the simplified ribbon: one row of its most-used commands (icons, label in the
 * tooltip) and a "…" menu with the others. `compact` renders like `full` (already icon-only).
 */
function SimplifiedGroupView({
  group,
  level,
  moreLabel,
}: {
  group: RibbonGroup;
  level: CollapseLevel;
  moreLabel?: string;
}) {
  if (level === 'collapsed') return <RibbonGroupView group={group} level={level} />;
  const { shown, rest } = simplifiedItems(group);
  const restGroup: RibbonGroup = { ...group, items: rest };
  return (
    <div
      className={`${styles.group} ${styles.simpleGroup}`}
      role="group"
      aria-label={group.label}
      data-group={group.id}
      data-level={level}
    >
      {shown.map((i) =>
        (i.simplifiedRender ?? i.render) ? (
          <div key={i.id} className={styles.control} data-control={i.id}>
            {i.simplifiedRender ?? i.render}
          </div>
        ) : (
          <RibbonButton key={i.id} item={{ ...i, size: 'small' }} mode="iconOnly" />
        ),
      )}
      {(rest.length > 0 || group.launcher) && (
        <Popover
          label={moreLabel ? `${group.label} · ${moreLabel}` : group.label}
          testId={`ribbon-group-more-${group.id}`}
          className={styles.simpleMore}
          trigger={<span aria-hidden="true">…</span>}
        >
          {(close) => <GroupMenu group={restGroup} close={close} />}
        </Popover>
      )}
    </div>
  );
}

/** Cache key of a group's measured widths: changes when its content or the layout changes. */
function groupKey(g: RibbonGroup, simplified: boolean, wide: boolean): string {
  const names = wide && g.items.some((i) => i.compactAs === 'narrowIcon') ? 'w' : '';
  const items = g.items.map((i) => `${i.id}:${i.label}:${i.size ?? ''}`).join(',');
  return `${simplified ? 's' : 'f'}${names}|${g.id}|${g.label}|${items}`;
}

type WidthCache = Map<string, Partial<GroupWidths>>;

function RibbonPanel({
  tab,
  cache,
  moreLabel,
  simplified,
}: {
  tab: RibbonTab;
  cache: WidthCache;
  moreLabel?: string;
  simplified: boolean;
}) {
  // Callback ref: the content element only exists while its tab is active.
  const [el, setEl] = useState<HTMLDivElement | null>(null);
  const [plan, setPlan] = useState<RibbonLayoutPlan & { growth: number }>(() => ({
    levels: tab.groups.map(() => 'full'),
    overflowFrom: tab.groups.length,
    growth: 0,
  }));
  const [width, setWidth] = useState<number | null>(null);
  const passes = useRef(0);
  const wide = (width ?? 0) >= NAMES_FROM;
  const keys = tab.groups.map((g) => groupKey(g, simplified, wide));
  const signature = keys.join('\n');

  // Track the available width.
  useLayoutEffect(() => {
    if (!el) return undefined;
    const read = () => {
      const cs = getComputedStyle(el);
      const inner =
        el.clientWidth - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0);
      passes.current = 0;
      setWidth(inner);
    };
    read();
    if (typeof ResizeObserver === 'undefined') {
      window.addEventListener('resize', read);
      return () => window.removeEventListener('resize', read);
    }
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, [el]);

  // A group that changes size by itself (a gallery filled in once its data arrives) asks for a
  // new plan too; the observer reports sizes asynchronously, it never forces a layout.
  const [resized, setResized] = useState(0);
  useLayoutEffect(() => {
    if (!el || typeof ResizeObserver === 'undefined') return undefined;
    // The first report may already carry the new size (data that arrived within the frame), so
    // sizes are compared with the recorded ones; layout is clean here, reading them is free.
    const ro = new ResizeObserver((entries) => {
      const changed = entries.some(({ target }) => {
        const node = target as HTMLElement;
        const key = keys.find((k) => k.split('|')[1] === node.dataset.group);
        const level = node.dataset.level as CollapseLevel | undefined;
        const known = key === undefined || !level ? undefined : cache.get(key)?.[level];
        return known === undefined || Math.abs(node.getBoundingClientRect().width - known) > 0.5;
      });
      if (!changed) return;
      passes.current = 0;
      setResized((n) => n + 1);
    });
    const watch = () => {
      for (const node of el.querySelectorAll<HTMLElement>(':scope > [data-group]'))
        ro.observe(node);
    };
    watch();
    // The panel's element is there one render before its groups.
    const added = new MutationObserver(watch);
    added.observe(el, { childList: true });
    return () => {
      added.disconnect();
      ro.disconnect();
    };
    // `keys` is derived from `signature`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [el, signature, plan, cache]);

  // After a render that may change the groups' widths (other groups, labels or sizes, another
  // level, another width): record the widths of the groups at their current level, then
  // re-plan. Converges because each level is measured at most once. Not after every render:
  // reading the widths forces a layout, which would delay every keystroke in the editors.
  const replan = useCallback(() => {
    if (!el || width === null || width <= 0) return;
    const groups = Array.from(el.querySelectorAll<HTMLElement>(':scope > [data-group]'));
    for (const node of groups) {
      // A group's key is s|f | id | label | items: it names the group's id.
      const index = keys.findIndex((k) => k.split('|')[1] === node.dataset.group);
      const key = keys[index];
      const level = node.dataset.level as CollapseLevel | undefined;
      if (key === undefined || !level) continue;
      const grown = node.querySelector<HTMLElement>('[data-ribbon-grown]');
      const measured = node.getBoundingClientRect().width - Number(grown?.dataset.ribbonGrown ?? 0);
      if (measured <= 0) continue;
      cache.set(key, { ...cache.get(key), [level]: measured });
    }
    const widths = keys.map((k, i) => ({
      ...estimateWidths(cache.get(k) ?? {}),
      ...(tab.groups[i]?.compactFirst ? { compactFirst: true } : {}),
      ...(tab.groups[i]?.collapseFirst ? { collapseFirst: true } : {}),
      collapseBelow: tab.groups[i]?.collapseBelow,
    }));
    // The one-row ribbon moves trailing groups into "…" before folding one into a dropdown.
    // Once "…" is there its real width counts: the reserve can be too wide by a whole group.
    const more = simplified ? el.querySelector<HTMLElement>(':scope > [data-overflow]') : null;
    const next = planRibbonLayout(widths, width, more?.getBoundingClientRect().width || 48, {
      overflowFirst: simplified,
    });
    // What the row leaves free goes to the group that grows (the galleries of a wide window).
    const at = tab.groups.findIndex((g) => g.grow);
    const grow = tab.groups[at]?.grow;
    const used = widths.reduce((sum, w, i) => sum + w[next.levels[i] ?? 'full'], 0);
    const fits = next.overflowFrom === keys.length && next.levels[at] !== 'collapsed';
    const growth =
      grow && fits && !simplified
        ? Math.max(0, Math.min(grow.max, Math.floor((width - used) / grow.step)))
        : 0;
    if (passes.current < 12 && !(samePlan(next, plan) && growth === plan.growth)) {
      passes.current += 1;
      setPlan({ ...next, growth });
    }
    // `keys` is derived from `signature`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [el, width, plan, signature, cache, resized, simplified]);

  useLayoutEffect(() => {
    passes.current = 0;
  }, [signature]);
  useLayoutEffect(replan, [replan]);

  const levels =
    plan.levels.length === tab.groups.length ? plan.levels : tab.groups.map(() => 'full' as const);
  const overflowFrom = Math.min(plan.overflowFrom, tab.groups.length);
  const hidden = tab.groups.slice(overflowFrom);
  return (
    <Tabs.Content
      ref={setEl}
      value={tab.id}
      className={`${styles.panel} ${simplified ? styles.simplePanel : ''}`}
      data-simplified={simplified ? 'true' : undefined}
      data-context={tab.context}
    >
      {tab.groups.slice(0, overflowFrom).map((g, i) =>
        simplified ? (
          <SimplifiedGroupView
            key={g.id}
            group={g}
            level={levels[i] ?? 'full'}
            moreLabel={moreLabel}
          />
        ) : (
          <GrowthContext.Provider key={g.id} value={g.grow ? plan.growth : 0}>
            <RibbonGroupView group={g} level={levels[i] ?? 'full'} wide={wide} />
          </GrowthContext.Provider>
        ),
      )}
      {hidden.length > 0 && (
        <div className={styles.more} data-overflow={hidden.length}>
          <Popover
            label={moreLabel ?? '…'}
            testId="ribbon-more"
            trigger={<span aria-hidden="true">…</span>}
          >
            {(close) => (
              <div className={styles.overflowMenu}>
                {hidden.map((g) => (
                  <section key={g.id} className={styles.overflowSection}>
                    <div className={styles.groupLabel}>{g.label}</div>
                    <GroupMenu group={g} close={close} />
                  </section>
                ))}
              </div>
            )}
          </Popover>
        </div>
      )}
    </Tabs.Content>
  );
}

interface TabState {
  tracker: ContextTracker;
  /** Active tab of an uncontrolled ribbon. */
  own: string | undefined;
  /** Tab decided by the ribbon over `base` (the parent's value when decided). */
  override: { tab: string; base: string | undefined } | null;
}

function sameTracker(a: ContextTracker, b: ContextTracker): boolean {
  return (
    a.lastPlain === b.lastPlain &&
    a.present.length === b.present.length &&
    a.present.every(
      (c, i) => c === b.present[i] && (a.occasions?.[c] ?? 0) === (b.occasions?.[c] ?? 0),
    )
  );
}

/** The auto-hidden ribbon shown over the document (UI-RIBBON-003); else its content as is. */
function RevealedPanel({ revealed, children }: { revealed: boolean; children: ReactNode }) {
  if (!revealed) return <>{children}</>;
  return (
    <div className={styles.revealed} data-testid="ribbon-revealed">
      {children}
    </div>
  );
}

/** A check box of the ribbon or its label. */
function isCheckBox(el: Element): boolean {
  const box = el.closest('label')?.querySelector('input') ?? el;
  return box instanceof HTMLInputElement && box.type === 'checkbox';
}

/** Ctrl+F1 handled once per key press even when several ribbons are mounted. */
const handledKeys = new WeakSet<Event>();

/**
 * Tabbed toolbar. Every button dispatches a registry command. When the window is
 * narrower than the groups, they collapse progressively (see `planRibbonLayout`):
 * labels first, then whole groups into dropdowns, then trailing groups into a
 * "more" menu — the ribbon never overlaps or scrolls horizontally.
 *
 * Contextual tabs (`context`) follow the regular ones under their header label and are
 * activated when their object gets selected (see `decideActiveTab`). The simplified layout
 * shows one row per tab; the collapsed ribbon keeps only the tab strip (Ctrl+F1) and shows a
 * tab's commands over the document when the tab is clicked.
 */
export function Ribbon({
  tabs: builtTabs,
  value,
  onValueChange,
  onFocusReleased,
  trailing,
  moreLabel,
  labels,
  simplified: forceSimplified,
  autoActivate,
  fileMenu,
  keyTips = true,
  keyTipOverrides,
  customization,
  resolveItem,
  customizeMenu,
}: RibbonProps) {
  const [menu, setMenu] = useState<{ x: number; y: number; command?: string } | null>(null);
  const tabs = customization
    ? applyRibbonCustomization(builtTabs, customization, resolveItem)
    : builtTabs;
  // Measured widths survive re-renders; the map is mutated in layout effects only.
  const [cache] = useState<WidthCache>(() => new Map());
  const prefs = useRibbonPrefs();
  const simplified = forceSimplified ?? prefs.simplified;
  const autoHide = prefs.autoHide;
  // The auto-hidden ribbon wins over the collapsed one.
  const collapsed = prefs.collapsed && !autoHide;
  const more = labels?.more ?? moreLabel;
  const controlled = value !== undefined;
  const [st, setSt] = useState<TabState>(() => ({
    tracker: EMPTY_TRACKER,
    own: tabs[0]?.id,
    override: null,
  }));
  // The parent's (or own) tab, unless the ribbon decided another one the parent has not
  // adopted yet (a context appeared, or the active one went away).
  const base = controlled ? value : st.own;
  const requested = st.override && st.override.base === base ? st.override.tab : base;
  const decision = decideActiveTab(tabs, requested, st.tracker, autoActivate);
  const active = decision.value;
  const override = active !== base && active !== undefined ? { tab: active, base } : null;
  const own = controlled ? st.own : active;
  // Adjust the state during render (no effect, no extra commit) when the decision moved on.
  if (
    !sameTracker(decision.tracker, st.tracker) ||
    own !== st.own ||
    override?.tab !== st.override?.tab ||
    override?.base !== st.override?.base
  ) {
    setSt({ tracker: decision.tracker, own, override });
  }
  // Tell a controlled parent about the decided tab.
  useEffect(() => {
    if (controlled && active !== undefined && active !== value) onValueChange?.(active);
  }, [controlled, active, value, onValueChange]);
  const [peekOpen, setPeek] = useState(false);
  const peek = peekOpen && collapsed;
  // Auto-hide mode: the ribbon is shown over the document after a click on the bar or Alt.
  const [revealedOpen, setRevealed] = useState(false);
  const revealed = revealedOpen && autoHide;
  const hidden = autoHide && !revealed;
  const downOnActive = useRef<boolean | null>(null);
  /** The list or box of the ribbon in use was opened with the mouse. */
  const byMouse = useRef(false);
  const root = useRef<HTMLDivElement>(null);
  // The ribbon keeps the height of its tallest tab (per layout and density): switching tabs,
  // or a contextual tab appearing under the pointer, never moves the document.
  const density = useDensity();
  const heightKey = `${simplified ? 's' : 'f'}|${density}`;
  const [tallest, setTallest] = useState<Record<string, number>>({});
  const [bodyEl, setBodyEl] = useState<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!bodyEl || typeof ResizeObserver === 'undefined') return undefined;
    const ro = new ResizeObserver(() => {
      const panel = bodyEl.querySelector<HTMLElement>(
        ':scope > [role="tabpanel"][data-state="active"]',
      );
      const h = panel?.offsetHeight ?? 0;
      if (h > 0) setTallest((m) => ((m[heightKey] ?? 0) >= h ? m : { ...m, [heightKey]: h }));
    });
    ro.observe(bodyEl);
    return () => ro.disconnect();
  }, [bodyEl, heightKey]);

  const select = (v: string) => {
    setSt((s) => ({ ...s, own: controlled ? s.own : v, override: null }));
    onValueChange?.(v);
  };

  /** A box of the ribbon with the keyboard gives it back to the document. */
  const release = () => {
    const el = document.activeElement;
    if (!(el instanceof HTMLElement) || !root.current?.contains(el)) return;
    // Leaving the box applies what was typed there.
    el.blur();
    onFocusReleased?.();
  };

  // Ctrl+F1: collapse / expand the ribbon.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey && e.key === 'F1') || e.altKey || e.shiftKey || e.metaKey) return;
      e.preventDefault();
      setPeek(false);
      if (handledKeys.has(e)) return;
      handledKeys.add(e);
      toggleRibbonCollapsed();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  // The collapsed ribbon (or the auto-hidden one) shown over the document closes on outside
  // click and Escape.
  const floating = peek || revealed;
  /** A choice in one of its menus closes it as a command does. */
  const hideFloating = useCallback(() => {
    setPeek(false);
    setRevealed(false);
  }, []);
  useEffect(() => {
    if (!floating) return undefined;
    const onDown = (e: MouseEvent) => {
      const t = e.target;
      if (!(t instanceof Node) || root.current?.contains(t)) return;
      if (t instanceof Element && t.closest('[data-bo-popover]')) return;
      setPeek(false);
      setRevealed(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setPeek(false);
      setRevealed(false);
    };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('keydown', onKey);
    };
  }, [floating]);

  const arranged = arrangeTabs(tabs);
  const trigger = (t: RibbonTab) => (
    <Tabs.Trigger
      key={t.id}
      value={t.id}
      className={styles.tab}
      data-tab={t.id}
      data-context={t.context}
      // The desktop does not write it beside the tab.
      aria-description={t.context && labels?.contexts?.[t.context]}
      // Runs before the tab activates on mouse down: was it the shown tab already?
      onMouseDown={(e) => {
        downOnActive.current = t.id === active;
        if (e.button !== 0 || e.ctrlKey) return;
        // The keyboard stays in the document: Ctrl+Z, Ctrl+V or Delete go on working there.
        e.preventDefault();
        release();
        if (t.id !== active) select(t.id);
      }}
      onClick={() => {
        const again = downOnActive.current ?? t.id === active;
        downOnActive.current = null;
        if (collapsed) setPeek((p) => (again ? !p : true));
      }}
      // Double-click a tab: collapse / expand the ribbon.
      onDoubleClick={() => {
        setPeek(false);
        toggleRibbonCollapsed();
      }}
    >
      {t.label}
    </Tabs.Trigger>
  );
  const showBody = (!collapsed || peek) && !hidden;
  const stripTabs = [...arranged.plain, ...arranged.contexts.flatMap((c) => c.tabs)];
  // Running a command from the ribbon shown over the document closes it.
  const onBodyClick = (e: ReactMouseEvent) => {
    if (!floating) return;
    const t = e.target;
    if (t instanceof Element && t.closest('button[data-command]')) {
      setPeek(false);
      setRevealed(false);
    }
  };
  // A narrow window scrolls the one-row tab strip: keep the selected tab whole in view
  // (scrollLeft is whole pixels, so round the distance up).
  useLayoutEffect(() => {
    const list = root.current?.querySelector<HTMLElement>('[role="tablist"]');
    const sel = list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    if (!list || !sel || list.scrollWidth <= list.clientWidth) return;
    const s = list.getBoundingClientRect();
    const t = sel.getBoundingClientRect();
    if (t.right > s.right) list.scrollLeft += Math.ceil(t.right - s.right);
    else if (t.left < s.left) list.scrollLeft -= Math.ceil(s.left - t.left);
  }, [active]);
  return (
    <Tooltip.Provider delayDuration={400}>
      <Tabs.Root
        ref={root}
        className={styles.ribbon}
        data-testid="ribbon"
        // Window chrome (ADR-0016): the desktop backdrop shows through down to here.
        data-bo-chrome=""
        data-f6-region="ribbon"
        data-simplified={simplified ? 'true' : undefined}
        data-collapsed={collapsed ? 'true' : undefined}
        data-autohide={autoHide ? 'true' : undefined}
        data-revealed={revealed ? 'true' : undefined}
        value={active}
        onValueChange={select}
        onMouseDown={(e) => {
          const el = e.target;
          byMouse.current = el instanceof Element && !!el.closest('select');
          // A check box switches without taking the keyboard from the document.
          if (el instanceof Element && isCheckBox(el)) e.preventDefault();
        }}
        onKeyDown={(e) => {
          if (e.target instanceof HTMLSelectElement) byMouse.current = false;
        }}
        onChange={(e) => {
          if (byMouse.current && e.target instanceof HTMLSelectElement) release();
        }}
        onContextMenu={
          customizeMenu
            ? (e) => {
                const t = e.target;
                if (t instanceof Element && t.closest('input, textarea, select')) return;
                e.preventDefault();
                const el =
                  t instanceof Element ? t.closest<HTMLElement>('button[data-command]') : null;
                const command = el?.dataset.launcher ? undefined : el?.dataset.command;
                setMenu({ x: e.clientX, y: e.clientY, command });
              }
            : undefined
        }
      >
        {hidden && (
          <button
            type="button"
            className={styles.autoHideBar}
            data-testid="ribbon-autohide-bar"
            aria-expanded={false}
            aria-label={labels?.showRibbon}
            title={labels?.showRibbon ? `${labels.showRibbon} (Alt)` : undefined}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setRevealed(true)}
          />
        )}
        {!hidden && (
          <RevealedPanel revealed={revealed}>
            <div className={styles.tabStrip}>
              {fileMenu && (
                <button
                  type="button"
                  className={`${styles.tab} ${styles.fileTab}`}
                  data-testid="file-tab"
                  aria-haspopup="dialog"
                  aria-expanded={!!fileMenu.open}
                  onClick={() => {
                    setPeek(false);
                    setRevealed(false);
                    fileMenu.onOpen();
                  }}
                >
                  {fileMenu.label}
                </button>
              )}
              <Tabs.List className={styles.tabList}>
                {arranged.plain.map(trigger)}
                {arranged.contexts.map((c) => (
                  <div
                    key={c.context}
                    className={styles.contextGroup}
                    data-context-group={c.context}
                    role="presentation"
                  >
                    {labels?.contexts?.[c.context] && (
                      <span className={styles.contextLabel} aria-hidden="true">
                        {labels.contexts[c.context]}
                      </span>
                    )}
                    {c.tabs.map(trigger)}
                  </div>
                ))}
              </Tabs.List>
              {labels?.simplified && (
                <button
                  type="button"
                  className={styles.modeButton}
                  data-testid="ribbon-simplified"
                  aria-pressed={simplified}
                  aria-label={labels.simplified}
                  title={labels.simplified}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => setRibbonPrefs({ simplified: !simplified })}
                >
                  {simplified ? <Rows3 size={16} /> : <Rows2 size={16} />}
                </button>
              )}
              {labels?.collapse && labels.expand && (
                <button
                  type="button"
                  className={styles.modeButton}
                  data-testid="ribbon-collapse"
                  aria-expanded={!collapsed}
                  aria-keyshortcuts="Control+F1"
                  aria-label={collapsed ? labels.expand : labels.collapse}
                  title={`${collapsed ? labels.expand : labels.collapse} (Ctrl+F1)`}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    setPeek(false);
                    toggleRibbonCollapsed();
                  }}
                >
                  {collapsed ? <ChevronDown size={16} /> : <ChevronUp size={16} />}
                </button>
              )}
              {labels?.autoHide && (
                <button
                  type="button"
                  className={styles.modeButton}
                  data-testid="ribbon-autohide"
                  aria-pressed={autoHide}
                  aria-label={labels.autoHide}
                  title={labels.autoHide}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    setPeek(false);
                    setRevealed(false);
                    toggleRibbonAutoHide();
                  }}
                >
                  <PanelTopClose size={16} />
                </button>
              )}
              {trailing}
            </div>
            {showBody && (
              <div
                ref={setBodyEl}
                style={{ minHeight: tallest[heightKey] }}
                className={peek ? styles.peek : styles.body}
                data-testid={peek ? 'ribbon-peek' : undefined}
                onClick={onBodyClick}
              >
                <FoldedGroupContext.Provider value={floating ? hideFloating : null}>
                  {tabs.map((t) => (
                    <RibbonPanel
                      key={t.id}
                      tab={t}
                      cache={cache}
                      moreLabel={more}
                      simplified={simplified}
                    />
                  ))}
                </FoldedGroupContext.Provider>
              </div>
            )}
          </RevealedPanel>
        )}
        {keyTips && (
          <KeyTipsLayer
            root={root}
            tabs={stripTabs}
            file={fileMenu ? { label: fileMenu.label, onOpen: fileMenu.onOpen } : undefined}
            overrides={keyTipOverrides}
            onTab={(id) => {
              select(id);
              if (collapsed) setPeek(true);
            }}
            // Auto-hidden ribbon: Alt / F10 shows it first (same render as the KeyTips).
            onShow={autoHide ? () => setRevealed(true) : undefined}
          />
        )}
      </Tabs.Root>
      {menu && customizeMenu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          label={customizeMenu.labels.menu}
          testId="context-menu-ribbon"
          onClose={() => setMenu(null)}
          items={customizeLines(customizeMenu, menu.command)}
        />
      )}
    </Tooltip.Provider>
  );
}

function customizeLines(m: RibbonCustomizeMenu, command: string | undefined): MenuLine[] {
  const lines: MenuLine[] = [];
  if (command) {
    const has = m.inQat(command);
    lines.push(
      {
        id: has ? 'ribbon.removeFromQat' : 'ribbon.addToQat',
        label: has ? m.labels.removeFromQat : m.labels.addToQat,
        onSelect: () => m.onToggleQat(command),
      },
      { separator: true },
    );
  }
  lines.push(
    {
      id: 'options.customizeRibbon',
      label: m.labels.customizeRibbon,
      onSelect: m.onCustomizeRibbon,
    },
    { id: 'options.customizeQat', label: m.labels.customizeQat, onSelect: m.onCustomizeQat },
  );
  return lines;
}

/** Ribbon strings from the shared i18n keys (`ribbon.mode.*`, `ribbon.context.*`). */
export function ribbonLabels(t: (key: string) => string): RibbonLabels {
  const contexts: Partial<Record<RibbonContext, string>> = {};
  for (const c of RIBBON_CONTEXTS) contexts[c] = t(`ribbon.context.${c}`);
  return {
    more: t('ribbon.more'),
    contexts,
    simplified: t('ribbon.mode.simplified'),
    collapse: t('ribbon.mode.collapse'),
    expand: t('ribbon.mode.expand'),
    autoHide: t('ribbon.mode.autoHide'),
    showRibbon: t('ribbon.mode.showRibbon'),
  };
}
