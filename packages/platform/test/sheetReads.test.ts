/**
 * Commands listed as `read` are neither counted as changes (no recovery copy, no question on
 * closing) nor refused in a read-only file: here the real engine shows that the saved file is
 * the same after each of them.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, expect, it } from 'vitest';
import { initSync, WasmSheet } from '@blueoffice/engine-wasm';
import type { SheetCommand } from '../src';
import { SHEET_COMMAND_KINDS } from '../src/sheetCommandKinds';

const root = join(__dirname, '..', '..', '..');
const corpus = (name: string) => readFileSync(join(root, 'tests', 'corpus', name));

const map = (name: string) =>
  readFileSync(join(root, 'crates/bo-sheet/tests/data/maps/synthetic-squares', name), 'utf8');
const folder = join(root, 'assets', 'fonts');
const manifest = JSON.parse(readFileSync(join(folder, 'manifest.json'), 'utf8')) as {
  fonts: string[];
};
const fonts = manifest.fonts.map((f) => readFileSync(join(folder, f)));

const SAMPLES = [
  'sheet/writer-pivot-slicers-1.xlsx',
  'sheet/writer-timelines-1.xlsx',
  'sheet/writer-charts-1.xlsx',
  'sheet/writer-form-controls-1.xlsx',
  'sheet/writer-cell-media-1.xlsx',
  'sheet/smartart-1.xlsx',
  'sheet/shapegroup-1.xlsx',
  'sheet/sparklines-1.xlsx',
  'sheet/datamodel-1.xlsx',
  'sheet/query-1.xlsx',
  'sheet/tables-1.xlsx',
  'sheet/threaded-1.xlsx',
  'sheet/names-1.xlsx',
  'macro/macro-vba.xlsm',
];

const range = { r0: 0, c0: 0, r1: 5, c1: 2 };
const at = { sheet: 0, row: 1, col: 1 };
const view = { scrollX: 0, scrollY: 0, width: 600, height: 400 };
const box = { sheet: 0, range };
const source = { kind: 'table', table: 'Table1' } as const;

/** One call of each; those that only look at a sheet are the default. */
const CALLS: Partial<Record<SheetCommand['cmd'], SheetCommand[]>> = {
  autoSum: [{ cmd: 'autoSum', ...box }],
  cellImageBackgroundPreview: [{ cmd: 'cellImageBackgroundPreview', ...at }],
  cellImageInfo: [{ cmd: 'cellImageInfo', ...at }],
  cellMedia: [{ cmd: 'cellMedia', id: '1' }],
  cellMediaState: [{ cmd: 'cellMediaState', ...at }],
  chartGallery: [{ cmd: 'chartGallery', sheet: 0, index: 0 }],
  chartTemplateExport: [{ cmd: 'chartTemplateExport', template: { name: 'a', kind: 'column' } }],

  checkFormula: [{ cmd: 'checkFormula', formula: '=SUM(A1:A3)' }],
  checkInput: [{ cmd: 'checkInput', ...at, input: '5' }],
  clipData: [{ cmd: 'clipData', name: 'a.xlsx' }],
  columnEntries: [{ cmd: 'columnEntries', ...at }],
  compareWorkbook: [
    {
      cmd: 'compareWorkbook',
      name: 'b.xlsx',
      base64: corpus('sheet/names-2.xlsx').toString('base64'),
    },
  ],
  copy: [
    { cmd: 'copy', ...box },
    { cmd: 'copy', ...box, cut: true },
  ],
  dataEdge: [{ cmd: 'dataEdge', ...at, dir: 'down' }],
  drawings: [{ cmd: 'drawings', sheet: 0, view }],
  equation: [{ cmd: 'equation', sheet: 0, index: 0 }],
  evaluateFormula: [{ cmd: 'evaluateFormula', ...at }],
  evaluateText: [{ cmd: 'evaluateText', ...at, formula: '=1+A1' }],
  filterState: [{ cmd: 'filterState', ...at }],
  filterValues: [{ cmd: 'filterValues', sheet: 0, col: 0, row: 0 }],
  find: [{ cmd: 'find', query: 'a' }],
  findCells: [{ cmd: 'findCells', spec: { query: 'a' } }],
  flashFillPreview: [{ cmd: 'flashFillPreview', ...at, text: 'a' }],
  forecastInfo: [{ cmd: 'forecastInfo', sheet: 0, range: { r0: 40, c0: 9, r1: 45, c1: 10 } }],
  formatState: [{ cmd: 'formatState', ...at }],
  goTo: [{ cmd: 'goTo', ...at, text: 'B2' }],
  grammarIgnore: [{ cmd: 'grammarIgnore', rule: 'a', text: 'b' }],
  hideInk: [{ cmd: 'hideInk', hidden: true }],
  imageLoaded: [{ cmd: 'imageLoaded', url: 'https://example.vn/a.png', error: 'blocked' }],
  mergeCheck: [{ cmd: 'mergeCheck', ...box }],
  modelCheck: [{ cmd: 'modelCheck', expression: '1+1' }],
  modelDetect: [
    { cmd: 'modelDetect', fromTable: 'Bảng3', fromColumn: 'SL', toTable: 'Bảng3', toColumn: 'SL' },
  ],
  modelEvaluate: [{ cmd: 'modelEvaluate', expression: '1+1' }],
  notes: [{ cmd: 'notes', sheet: 0, view }],
  numberSamples: [{ cmd: 'numberSamples', ...at, items: [{ code: '0.00', value: 1 }] }],
  occupied: [{ cmd: 'occupied', ...box }],
  pageCellRect: [{ cmd: 'pageCellRect', ...at, page: 0 }],
  pageHit: [{ cmd: 'pageHit', sheet: 0, page: 0, x: 100, y: 100 }],
  pivotActiveField: [{ cmd: 'pivotActiveField', ...at }],
  pivotFieldItems: [{ cmd: 'pivotFieldItems', sheet: 0, index: 0, field: 0, hidden: [] }],
  pivotSource: [{ cmd: 'pivotSource', ...box }],
  preview: [
    { cmd: 'preview', edit: { cmd: 'clearFormats', ...box } as SheetCommand },
    { cmd: 'preview', edit: null },
  ],
  queryGet: [{ cmd: 'queryGet', name: 'Doanh số' }],
  queryInspect: [{ cmd: 'queryInspect', source }],
  queryPreview: [{ cmd: 'queryPreview', query: { name: 'a', source, steps: [] } }],
  querySource: [
    {
      cmd: 'querySource',
      key: 'a.csv',
      access: 'file',
      files: [{ name: 'a.csv', data: 'YSxiCjEsMg==' }],
    },
  ],
  quickAnalysis: [{ cmd: 'quickAnalysis', ...box }],
  rangeFormat: [{ cmd: 'rangeFormat', sheet: 0, ranges: [range] }],
  rangeStats: [{ cmd: 'rangeStats', sheet: 0, ranges: [range] }],
  recommendCharts: [{ cmd: 'recommendCharts', ...box }],
  recommendPivots: [{ cmd: 'recommendPivots', ...box }],
  region: [{ cmd: 'region', ...box }],
  registerMapDataset: [
    {
      cmd: 'registerMapDataset',
      manifest: map('dataset.json'),
      boundaries: map('squares.geojson'),
    },
  ],
  resolve: [{ cmd: 'resolve', sheet: 0, text: 'B2' }],
  setIdentity: [{ cmd: 'setIdentity', names: ['An'] }],
  setOwnView: [{ cmd: 'setOwnView', sheet: 0, on: true }],
  setReadOnly: [
    { cmd: 'setReadOnly', on: true },
    { cmd: 'setReadOnly', on: false },
  ],
  setUiLanguage: [{ cmd: 'setUiLanguage', language: 'vi-VN' }],
  shapeText: [{ cmd: 'shapeText', sheet: 0, index: 0 }],
  showEditableRegions: [{ cmd: 'showEditableRegions', on: true }],
  sizeOf: [{ cmd: 'sizeOf', sheet: 0, rows: false, index: 1 }],
  smartArtInfo: [{ cmd: 'smartArtInfo', sheet: 0, index: 0 }],
  smartArtNodeAt: [{ cmd: 'smartArtNodeAt', sheet: 0, index: 0, node: 0 }],
  sortColors: [{ cmd: 'sortColors', ...box, key: 0 }],
  sortRegion: [{ cmd: 'sortRegion', ...box }],
  specialCells: [{ cmd: 'specialCells', ...at, ranges: [range], kind: 'constants' }],
  spellAddWord: [{ cmd: 'spellAddWord', word: 'abcx' }],
  spellIgnore: [{ cmd: 'spellIgnore', word: 'abcx' }],
  spellText: [{ cmd: 'spellText', text: 'a wrogn word' }],
  takeClip: [{ cmd: 'takeClip', html: '<table><tr><td>1</td></tr></table>' }],
  template: [{ cmd: 'template', id: 'budget', lang: 'en', today: 46000 }],
  textToColumnsGuess: [{ cmd: 'textToColumnsGuess', ...box }],
  traceArrows: [{ cmd: 'traceArrows', ...at }],
  unlockProtectedRange: [{ cmd: 'unlockProtectedRange', sheet: 0, name: 'a' }],
  unlockWrite: [{ cmd: 'unlockWrite', password: 'a' }],
  validation: [{ cmd: 'validation', ...at }],
  validationRules: [{ cmd: 'validationRules', ...at, ranges: [range] }],
  watchValues: [{ cmd: 'watchValues', cells: [at] }],
};

/** Part of saving itself: where the user is in the workbook, and the type of the file. */
const WITH_THE_SAVE = ['setPlaces', 'saveFormat'];

beforeAll(() => {
  initSync({
    module: readFileSync(join(root, 'packages', 'engine-wasm', 'pkg', 'bo_wasm_bg.wasm')),
  });
});

it('no command listed as a question changes the saved file', { timeout: 300_000 }, () => {
  const reads = Object.entries(SHEET_COMMAND_KINDS)
    .filter(([cmd, kind]) => kind === 'read' && !WITH_THE_SAVE.includes(cmd))
    .map(([cmd]) => cmd as SheetCommand['cmd']);
  const template = { cmd: 'chartTemplateExport', template: { name: 'a', kind: 'column' } };
  const { base64 } = JSON.parse(new WasmSheet().exec(JSON.stringify(template))) as {
    base64: string;
  };
  CALLS.chartTemplateImport = [{ cmd: 'chartTemplateImport', base64 }];
  const changed = new Set<string>();
  const answered = new Set<string>();
  const refused = new Map<string, string>();
  for (const sample of SAMPLES) {
    const open = () => {
      const e = new WasmSheet();
      for (const f of fonts) e.addFont(f);
      e.setLocale('en-US');
      e.open(corpus(sample), sample.split('/')[1]!);
      // The file as this engine writes it, not the opened bytes.
      const numbers = [1, 2, 3, 4, 5, 6].flatMap((n) => [
        [39 + n, 9, String(n)],
        [39 + n, 10, String(n * n)],
      ]);
      e.setInputs(0, JSON.stringify(numbers));
      return e;
    };
    let e = open();
    const save = () => Buffer.from(e.save('xlsx', 0));
    let before = save();
    expect(save().equals(before), `${sample}: two saves differ`).toBe(true);
    for (const cmd of reads) {
      const calls = CALLS[cmd] ?? [{ cmd, sheet: 0 } as SheetCommand];
      for (const call of calls) {
        try {
          e.exec(JSON.stringify(call));
          answered.add(cmd);
        } catch (err) {
          refused.set(cmd, String(err).slice(0, 160));
        }
      }
      if (save().equals(before)) continue;
      changed.add(cmd);
      e.free();
      e = open();
      before = save();
    }
    e.free();
  }
  expect([...changed]).toEqual([]);
  // A command that every sample refused shows nothing.
  expect([...refused].filter(([cmd]) => !answered.has(cmd))).toEqual([]);
});
