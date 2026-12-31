/// <reference lib="webworker" />
/**
 * Web Worker hosting the BlueSheet WASM engine (`WasmSheet`), separate from
 * the document engine worker so a large recalculation never blocks either.
 */
import init, { setRegion, WasmSheet } from '@blueoffice/engine-wasm';
import wasmUrl from '@blueoffice/engine-wasm/wasm?url';
import type { SheetMethod } from '../sheet';
import { localNow } from './localNow';
import type { Region } from './region';

declare const self: DedicatedWorkerGlobalScope;

export type SheetWorkerRequest =
  | {
      id: number;
      method: 'init';
      fonts: Uint8Array[];
      /** Language of the interface. */
      locale: string;
      /** Region of the numbers; `null` = they follow `locale`. */
      region: Region | null;
    }
  /** Spelling dictionary (`.aff`, `.dic`) loaded after start-up (CORE-SPELL-006). */
  | { id: number; method: 'loadDictionary'; aff: Uint8Array; dic: Uint8Array }
  | { id: number; method: SheetMethod; args: unknown[] };

let engine: WasmSheet | null = null;

const n = (x: unknown): number => Number(x);
const s = (x: unknown): string => String(x);
const parse = (json: string): unknown => JSON.parse(json);

function dispatch(e: WasmSheet, method: SheetMethod, a: unknown[]): unknown {
  switch (method) {
    case 'open':
      return parse(e.open(a[0] as Uint8Array, s(a[1]), a[2] == null ? undefined : s(a[2])));
    case 'newWorkbook':
      return parse(e.newWorkbook(s(a[0])));
    case 'info':
      return parse(e.info());
    case 'render':
      return parse(e.render(n(a[0]), n(a[1]), n(a[2]), n(a[3]), n(a[4])));
    case 'hitTest':
      return parse(e.hitTest(n(a[0]), n(a[1]), n(a[2]), n(a[3]), n(a[4]), n(a[5]), n(a[6])));
    case 'rangeRect':
      return parse(
        e.rangeRect(
          n(a[0]),
          n(a[1]),
          n(a[2]),
          n(a[3]),
          n(a[4]),
          n(a[5]),
          n(a[6]),
          n(a[7]),
          n(a[8]),
        ),
      );
    case 'contentSize': {
      const r = e.contentSize(n(a[0]));
      return [r[0] ?? 0, r[1] ?? 0, r[2] ?? 0];
    }
    case 'cell':
      return parse(e.cell(n(a[0]), n(a[1]), n(a[2])));
    case 'setInputs':
      return e.setInputs(n(a[0]), s(a[1]));
    case 'structural':
      return e.structural(n(a[0]), Boolean(a[1]), n(a[2]), n(a[3]), Boolean(a[4]));
    case 'undo':
      return e.undo();
    case 'redo':
      return e.redo();
    case 'addSheet':
      return e.addSheet(a[0] == null ? undefined : s(a[0]));
    case 'renameSheet':
      return e.renameSheet(n(a[0]), s(a[1]));
    case 'deleteSheet':
      return e.deleteSheet(n(a[0]));
    case 'save':
      return e.save(s(a[0]), n(a[1]));
    case 'exportPdf':
      return e.exportPdf();
    case 'printPdf':
      return e.printPdf(s(a[0]));
    case 'printPreview':
      return parse(e.printPreview(s(a[0]), n(a[1])));
    case 'exec':
      return parse(e.exec(s(a[0])));
    case 'collabStart':
      return parse(e.collabStart(Boolean(a[0]), n(a[1])));
    case 'collabLocal':
      return parse(e.collabLocal());
    case 'collabApply':
      return parse(e.collabApply(s(a[0])));
    case 'collabSync':
      return parse(e.collabSync(Boolean(a[0]), Boolean(a[1]), Boolean(a[2])));
    case 'collabStop':
      e.collabStop();
      return null;
    case 'glyphs':
      return parse(e.glyphOutlines(n(a[0]), Uint16Array.from(a[1] as number[])));
  }
}

/** Cells of the formula engine built between two messages (some tens of milliseconds). */
const IDLE_CELLS = 10_000;
let idle: ReturnType<typeof setTimeout> | undefined;

/**
 * A file opens without its formula engine; it is built in slices while nothing else is asked,
 * so that the first edit does not wait for all of it.
 */
function prepareWhenIdle(delay: number): void {
  clearTimeout(idle);
  idle = setTimeout(() => {
    if (engine?.prepareCalculation(IDLE_CELLS)) prepareWhenIdle(0);
  }, delay);
}

self.onmessage = async (ev: MessageEvent<SheetWorkerRequest>) => {
  const req = ev.data;
  try {
    let result: unknown;
    if (req.method === 'init') {
      if (!engine) {
        await init({ module_or_path: wasmUrl });
        if (req.region) setRegion(JSON.stringify(req.region));
        engine = new WasmSheet();
        if (req.region) {
          engine.exec(
            JSON.stringify({ cmd: 'setUiLanguage', language: req.locale, numbers: true }),
          );
        } else engine.setLocale(req.locale);
        for (const f of req.fonts) engine.addFont(f);
      }
      result = null;
    } else if (req.method === 'loadDictionary') {
      if (!engine) throw new Error('engine.notInitialized');
      engine.loadDictionary(req.aff, req.dic);
      result = null;
    } else {
      if (!engine) throw new Error('engine.notInitialized');
      engine.setNow(localNow());
      result = dispatch(engine, req.method, req.args);
      // After the first view of the file is drawn.
      if (req.method === 'open') prepareWhenIdle(500);
    }
    const transfer = result instanceof Uint8Array ? [result.buffer as ArrayBuffer] : [];
    self.postMessage({ id: req.id, ok: true, result }, transfer);
  } catch (e) {
    self.postMessage({ id: req.id, ok: false, error: e instanceof Error ? e.message : String(e) });
  }
};
