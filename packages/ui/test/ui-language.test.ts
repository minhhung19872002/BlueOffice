/**
 * Language of the interface: English by default, Vietnamese when chosen. Every text of the
 * interface lives in the locale files (`packages/i18n/src/locales`), so
 * - no Vietnamese text is written in the source of the interface,
 * - every key the source asks for exists (a missing one shows as `a.b.c` on screen),
 * - the English locale holds no Vietnamese, the Vietnamese one no left-over English sentence.
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

/** Letters only Vietnamese text of this project uses (Vietnamese alphabet with tone marks). */
const VIETNAMESE = /[ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ]/iu;

/**
 * Vietnamese in the source that no one reads as interface text. `lines`: the lines allowed in
 * the file (absent: the whole file is data).
 */
const ALLOWED: Record<string, { why: string; lines?: RegExp }> = {
  'packages/ui/src/symbols/keywords.ts': { why: 'search words of symbols, typed in Vietnamese' },
  'packages/ui/src/iconLibrary/data.json': { why: 'search words of pictures, typed in Vietnamese' },
  'packages/ui/src/symbols/catalog.ts': { why: 'the Vietnamese letters offered as symbols' },
  'packages/ui/src/searchRank.ts': { why: 'folding of đ for searching', lines: /replace\(/ },
  'packages/ui/src/icons/Icon.tsx': {
    why: 'text of the generated document docs/ui/icon-sources.md',
    lines: /^(: `Bluestar|'|\| )/,
  },
  'packages/editor/src/dictation.ts': { why: 'words of the spoken commands in Vietnamese' },
  'packages/editor/src/builtinBlocks.ts': {
    why: 'names of the library file, looked up to show their translation',
    lines: /^('[^']+': '[A-Za-z]+',|export const ADMIN_CATEGORY = )/,
  },
  'packages/editor/src/MergeBlockDialog.tsx': {
    why: 'column names recognised in the data of a mail merge',
    lines: /^\/\^\(/,
  },
  'packages/editor/src/MergeDialogs.tsx': {
    why: 'column name recognised as the address of a mail merge',
    lines: /e-\?mail\|thư/,
  },
  'packages/editor/src/FormFieldDialogs.tsx': {
    why: 'date picture offered for form fields',
    lines: /^date: \[/,
  },
  'packages/editor/src/TableToolDialogs.tsx': {
    why: 'number picture in dong offered for table formulas',
    lines: /NUMBER_FORMATS/,
  },
  'packages/platform/src/speech.ts': { why: 'language detection', lines: /VI_LETTER/ },
  'packages/platform/src/translation.ts': { why: 'language detection', lines: /VI_LETTER/ },
  'packages/sheet-editor/src/formulaEdit.ts': { why: 'letters of sheet names', lines: /À-/ },
  'apps/desktop/src-tauri/src/oidc_cmds.rs': {
    why: 'sign-in page in the browser, in both languages (it knows no preference)',
    lines: /<span lang=vi>/,
  },
};

/** English locale entries that name something Vietnamese. */
const ENGLISH_WITH_VIETNAMESE =
  /^(commands\.view\.toggleLanguage|backstage\.options\.language|docR6\.opt\.langVi|sheetEditor\.numFmt\.currencyVnd|spell\.why\.toneStyle|pageSetup\.nd30Hint|adminFormat\.ok|doc27\.hKeysBody|templates\..+)$/;

/** Vietnamese entries that read the same in English: names and formats. */
const SAME_IN_BOTH =
  /^(sign\.kind\.token|statusBar\.(items\.)?(caps|num|scroll)Lock|docR6\.opt\.langEn|doc20\.suite)$/;

function files(dir: string, keep: RegExp): string[] {
  return readdirSync(join(root, dir), { recursive: true })
    .map((f) => join(dir, String(f)).replaceAll('\\', '/'))
    .filter(
      (f) =>
        keep.test(f) &&
        !/\/(node_modules|locales|dist|pkg|target|gen)\//.test(f) &&
        !/\.(test|spec)\.tsx?$/.test(f) &&
        statSync(join(root, f)).isFile(),
    );
}

const read = (f: string) => readFileSync(join(root, f), 'utf8');

/** The source without comments (line numbers kept). */
function code(f: string): string {
  let s = read(f);
  if (f.endsWith('.json') || f.endsWith('.webmanifest')) return s;
  s = s.replace(/<!--[\s\S]*?-->|\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ''));
  s = s.replace(/(^|[\s;,{}()[\]])\/\/[^\n]*/g, '$1');
  // Tests inside a Rust file.
  if (f.endsWith('.rs')) s = s.replace(/^#\[cfg\(test\)\]\nmod \w+ \{[\s\S]*$/m, '');
  return s;
}

const packages = readdirSync(join(root, 'packages'))
  .map((p) => `packages/${p}/src`)
  .filter((p) => {
    try {
      return statSync(join(root, p)).isDirectory();
    } catch {
      return false;
    }
  });
const scripts = [...packages, 'apps/web/src', 'apps/desktop/src'].flatMap((d) =>
  files(d, /\.(tsx?|json)$/),
);
const shells = [
  'apps/web/index.html',
  'apps/desktop/index.html',
  ...files('apps/web/public', /\.(html|json|webmanifest|js)$/),
  ...files('apps/desktop/src-tauri', /(\/tauri[^/]*\.json|\/src\/.*\.rs)$/),
];

type Tree = { [key: string]: string | Tree };
function leaves(o: Tree, prefix = ''): [string, string][] {
  return Object.entries(o).flatMap(([k, v]): [string, string][] =>
    typeof v === 'string' ? [[prefix + k, v]] : leaves(v, `${prefix}${k}.`),
  );
}
const locale = (l: string) =>
  new Map(leaves(JSON.parse(read(`packages/i18n/src/locales/${l}.json`)) as Tree));
const en = locale('en-US');
const vi = locale('vi-VN');

/** `t('a.b')` finds `a.b` or its plural forms. */
const known = (key: string) => en.has(key) || en.has(`${key}_one`) || en.has(`${key}_other`);
const allKeys = [...en.keys()].join('\n');

/** The fixed parts of a template literal starting at `at` (after the backquote). */
function templateParts(s: string, at: number): string[] {
  const parts = [''];
  let depth = 0;
  for (let i = at; i < s.length; i++) {
    const c = s.charAt(i);
    if (depth === 0) {
      if (c === '`') return parts;
      if (c === '$' && s[i + 1] === '{') {
        depth = 1;
        i++;
        parts.push('');
      } else parts.push(parts.pop()! + c);
    } else if (c === '{') depth++;
    else if (c === '}') depth--;
  }
  return parts;
}
const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Keys `source` asks for that no locale has. */
function missingKeys(source: string): string[] {
  const out: string[] = [];
  const check = (key: string) => {
    if (!known(key)) out.push(key);
  };
  // t('a.b'), i18n.t("a.b"), labelKey: 'a.b', key: 'a.b'
  for (const m of source.matchAll(
    /(?:\bt\(|\b(?:\w+Key|key)(?::|=)\{?)\s*(['"])([A-Za-z]\w*(?:\.[\w-]+)+)\1(?!\s*,\s*\{[^}]*defaultValue)/g,
  ))
    check(m[2]!);
  // t(`a.${x}.b`): at least one key fits.
  for (const m of source.matchAll(/\bt\(\s*`/g)) {
    const parts = templateParts(source, m.index + m[0].length);
    if (parts.length === 1) check(parts[0]!);
    else if (/^[A-Za-z]\w*\./.test(parts[0]!)) {
      const re = new RegExp(`^${parts.map(escape).join('.*')}(_one|_other)?$`, 'm');
      if (!re.test(allKeys)) out.push(parts.join('${…}'));
    }
  }
  // const tl = (k: string, …) => t(`a.b.${k}`, …): the keys given to `tl`. A file may define
  // `tl` in several components with other prefixes: one of them has the key.
  const prefixes = new Map<string, string[]>();
  for (const m of source.matchAll(
    /const (\w+) = (?:useCallback\()?\s*\((\w+): string[^=]*=>\s*(?:\w+\.)?t\(`([\w.]+)\.\$\{\2\}`/g,
  ))
    prefixes.set(m[1]!, [...(prefixes.get(m[1]!) ?? []), m[3]!]);
  for (const [name, list] of prefixes)
    for (const u of source.matchAll(new RegExp(`\\b${name}\\(\\s*(['"])([\\w.-]+)\\1`, 'g')))
      if (!list.some((p) => known(`${p}.${u[2]!}`))) out.push(`${list[0]!}.${u[2]!}`);
  return out;
}

describe('language of the interface', () => {
  it('finds the source', () => {
    expect(scripts.length).toBeGreaterThan(300);
    expect(shells.length).toBeGreaterThan(10);
  });

  it('has no Vietnamese text in the source outside the locale files', () => {
    const found: string[] = [];
    for (const f of [...scripts, ...shells]) {
      const allowed = ALLOWED[f];
      if (allowed && !allowed.lines) continue;
      code(f)
        .split('\n')
        .forEach((line, i) => {
          if (VIETNAMESE.test(line) && !allowed?.lines?.test(line.trim()))
            found.push(`${f}:${i + 1}: ${line.trim().slice(0, 120)}`);
        });
    }
    expect(found).toEqual([]);
    // (Reads all of the source, for the first time in this run.)
  }, 30_000);

  it('keeps the allow list short: every entry is still needed', () => {
    const unused = Object.keys(ALLOWED).filter((f) => !VIETNAMESE.test(code(f)));
    expect(unused).toEqual([]);
  });

  it('asks only for keys the locales have', () => {
    const missing = scripts
      .filter((f) => /\.tsx?$/.test(f))
      .flatMap((f) => missingKeys(code(f)).map((k) => `${f}: ${k}`));
    expect(missing).toEqual([]);
  });

  it('sees a missing key in each form', () => {
    const src = [
      "t('no.such.key')",
      "labelKey: 'no.such.label'",
      't(`no.${x}.such`)',
      'const tl = (k: string) => t(`dlg.${k}`); tl("nope"); tl("ok")',
    ].join('\n');
    expect(missingKeys(src)).toEqual(['no.such.key', 'no.such.label', 'no.${…}.such', 'dlg.nope']);
    expect(missingKeys("t('dlg.ok'); t(`dlg.${x}`)")).toEqual([]);
  });

  it('has no Vietnamese in the English locale', () => {
    const found = [...en].filter(
      ([k, v]) => VIETNAMESE.test(v) && !ENGLISH_WITH_VIETNAMESE.test(k),
    );
    expect(found).toEqual([]);
  });

  it('has no English sentence left in the Vietnamese locale', () => {
    // The same text in both, with two words or more beside names, places and formats.
    const words = (v: string) =>
      v
        .replace(/\{\{.*?\}\}|\([^)]*\)/g, ' ')
        .split(/\s+/)
        .filter((w) => /^[A-Za-z][a-z]{2,}[.,:…]*$/.test(w));
    const found = [...vi].filter(
      ([k, v]) => en.get(k) === v && words(v).length >= 2 && !SAME_IN_BOTH.test(k),
    );
    expect(found).toEqual([]);
  });
});
