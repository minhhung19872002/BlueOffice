/**
 * Command registry (prompt §5.8): every feature is a command with an id;
 * ribbon, shortcuts, context menu and command palette all go through here.
 * Enabled/checked state is computed from the current editor state.
 */
export interface Command<S> {
  id: string;
  run: (state: S) => void | Promise<void>;
  isEnabled?: (state: S) => boolean;
  isChecked?: (state: S) => boolean;
  /** Shortcut in `Ctrl+Shift+K` form ("Ctrl" means Cmd on macOS). */
  shortcut?: string;
}

export class CommandRegistry<S> {
  private commands = new Map<string, Command<S>>();
  /** User shortcuts (CORE-UI-004): a combo replaces the default, `null` removes it. */
  private overrides = new Map<string, string | null>();
  /** Keys a command has beside its shortcut (`setMoreKeys`). */
  private moreKeys = new Map<string, readonly string[]>();
  /** Shortcuts that do not reach the page here (normalised). */
  private unreachable: ReadonlySet<string> = new Set();
  private repeatable: ((id: string) => boolean) | null = null;
  /** Last command run through `execute` that `repeatable` accepted (F4 "repeat"). */
  lastRepeatable: string | null = null;
  /** Commands the organization's policy turns off (`Platform.policy`): never enabled, never run. */
  private blocked: ((id: string) => boolean) | null = null;

  /** Turns commands off whatever their own state (organization policy). */
  setBlocked(pred: ((id: string) => boolean) | null): void {
    this.blocked = pred;
  }

  /** Further keys of commands; `unreachable`: keys the browser keeps, of no command here. */
  setMoreKeys(
    keys: Readonly<Record<string, readonly string[]>>,
    unreachable: readonly string[] = [],
  ): void {
    this.unreachable = new Set(unreachable.map(normalizeShortcut));
    this.moreKeys = new Map(
      Object.entries(keys).map(([id, list]) => [
        id,
        list.map(normalizeShortcut).filter((k) => !this.unreachable.has(k)),
      ]),
    );
  }

  /** Default keys that two or more commands have, with the commands. */
  clashes(): [key: string, ids: string[]][] {
    const owners = new Map<string, string[]>();
    for (const [id, c] of this.commands)
      for (const key of [...(c.shortcut ? [c.shortcut] : []), ...(this.moreKeys.get(id) ?? [])]) {
        const k = normalizeShortcut(key);
        owners.set(k, [...new Set([...(owners.get(k) ?? []), id])]);
      }
    return [...owners].filter(([, ids]) => ids.length > 1);
  }

  register(cmd: Command<S>): () => void {
    if (this.commands.has(cmd.id)) throw new Error(`command already registered: ${cmd.id}`);
    this.commands.set(cmd.id, cmd);
    return () => this.commands.delete(cmd.id);
  }

  has(id: string): boolean {
    return this.commands.has(id);
  }

  /** The command, with its effective shortcut (the user's one when customised). */
  get(id: string): Command<S> | undefined {
    const c = this.commands.get(id);
    if (!c || !this.overrides.has(id)) return c;
    return { ...c, shortcut: this.overrides.get(id) ?? undefined };
  }

  /** Shortcut the command was registered with (before user changes). */
  defaultShortcut(id: string): string | undefined {
    return this.commands.get(id)?.shortcut;
  }

  /** Effective shortcut of a command. */
  shortcut(id: string): string | undefined {
    if (this.overrides.has(id)) return this.overrides.get(id) ?? undefined;
    return this.commands.get(id)?.shortcut;
  }

  /** Replace the user shortcuts (`null`: shortcut removed); unknown ids are kept for later. */
  setShortcutOverrides(map: Readonly<Record<string, string | null>>): void {
    this.overrides = new Map(Object.entries(map));
  }

  shortcutOverrides(): Record<string, string | null> {
    return Object.fromEntries(this.overrides);
  }

  /** Commands remembered for "repeat last command" (F4); see `lastRepeatable`. */
  trackRepeat(pred: (id: string) => boolean): void {
    this.repeatable = pred;
  }

  /** Commands whose effective shortcut is `shortcut` (any form), optionally but one. */
  conflicts(shortcut: string, except?: string): string[] {
    const combo = normalizeShortcut(shortcut);
    return [...this.commands.keys()].filter((id) => {
      if (id === except) return false;
      const s = this.shortcut(id);
      return !!s && normalizeShortcut(s) === combo;
    });
  }

  ids(): string[] {
    return [...this.commands.keys()];
  }

  isEnabled(id: string, state: S): boolean {
    const c = this.commands.get(id);
    return !!c && !this.blocked?.(id) && (c.isEnabled?.(state) ?? true);
  }

  isChecked(id: string, state: S): boolean {
    return this.commands.get(id)?.isChecked?.(state) ?? false;
  }

  /** Run a command if it exists and is enabled. Returns whether it ran. */
  async execute(id: string, state: S): Promise<boolean> {
    const c = this.commands.get(id);
    if (!c || this.blocked?.(id) || !(c.isEnabled?.(state) ?? true)) return false;
    if (this.repeatable?.(id)) this.lastRepeatable = id;
    await c.run(state);
    return true;
  }

  /** The command bound to `shortcut` (`Ctrl+Shift+K` form, any case or modifier order). */
  findByShortcut(shortcut: string): Command<S> | undefined {
    const combo = normalizeShortcut(shortcut);
    for (const id of this.commands.keys()) {
      const s = this.shortcut(id);
      if (s && normalizeShortcut(s) === combo) return this.get(id);
    }
    return undefined;
  }

  /** Find the command bound to a keyboard event (by key, else by physical key: Ctrl+Shift+8 = Ctrl+*). */
  match(
    e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'> &
      Partial<Pick<KeyboardEvent, 'code'>>,
  ): Command<S> | undefined {
    // The keys of the number pad have names of their own, and are the plain keys else.
    const pad = NUMPAD[e.code ?? ''];
    const combos = pad ? [shortcutOf(withKey(e, pad)), shortcutOf(e)] : [shortcutOf(e)];
    const physical =
      /^(?:Digit|Key)([0-9A-Z])$/.exec(e.code ?? '')?.[1] ?? PUNCTUATION[e.code ?? ''];
    if (physical) combos.push(shortcutOf(withKey(e, physical)));
    // User shortcuts first, so a combo moved to another command wins over its default owner.
    for (const combo of combos) {
      for (const [id, s] of this.overrides) {
        if (s && this.commands.has(id) && normalizeShortcut(s) === combo) return this.get(id);
      }
      for (const [id, c] of this.commands) {
        if (this.overrides.has(id)) continue;
        if (c.shortcut && normalizeShortcut(c.shortcut) === combo) return c;
      }
      for (const [id, keys] of this.moreKeys)
        if (keys.includes(combo) && this.commands.has(id)) return this.get(id);
    }
    return undefined;
  }
}

/** Canonical form of a shortcut: `ctrl+shift+alt+key`, lower case. */
export function normalizeShortcut(s: string): string {
  const parts = s.split('+').map((p) => p.trim().toLowerCase());
  const key = parts.pop() ?? '';
  const mods = ['ctrl', 'shift', 'alt'].filter((m) => parts.includes(m));
  return [...mods, key].join('+');
}

/** Keys by physical position (Ctrl+Shift+= is Ctrl+Shift+Plus, Ctrl+Shift+. is Ctrl+Shift+>). */
const PUNCTUATION: Record<string, string> = {
  Equal: '=',
  Minus: '-',
  Period: '.',
  Comma: ',',
  BracketLeft: '[',
  BracketRight: ']',
  Semicolon: ';',
  Slash: '/',
  Space: 'Space',
};

/** Keys of the number pad that have a meaning of their own (`5` without Num Lock is Clear). */
const NUMPAD: Record<string, string> = {
  NumpadSubtract: 'NumMinus',
  NumpadAdd: 'NumPlus',
  Numpad5: 'Num5',
};

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/** (Not { ...e }: the modifier flags of a real KeyboardEvent are getters, not own fields.) */
const withKey = ({ ctrlKey, metaKey, shiftKey, altKey }: Press, key: string): Press => ({
  key,
  ctrlKey,
  metaKey,
  shiftKey,
  altKey,
});

function shortcutOf(e: Press): string {
  const mods: string[] = [];
  if (e.ctrlKey || e.metaKey) mods.push('ctrl');
  if (e.shiftKey) mods.push('shift');
  if (e.altKey) mods.push('alt');
  return [...mods, e.key === ' ' ? 'space' : e.key.toLowerCase()].join('+');
}
