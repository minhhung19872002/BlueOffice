import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { DRAWING_QUERY_COMMANDS } from '../src/drawingQueries';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

describe('DRAWING_QUERY_COMMANDS', () => {
  it.each(['hosted/src/readonly.ts', 'script/src/recorder.ts', 'editor/src/repeat.ts'])(
    'are read-only for %s',
    (file) => {
      expect(readFileSync(join(root, 'packages', file), 'utf8')).toContain(
        '...DRAWING_QUERY_COMMANDS',
      );
    },
  );

  it('are answered by the engine', () => {
    const engine = [
      'doc_drawing_layout.rs',
      'doc_points.rs',
      'doc_preview.rs',
      'doc_shapestyle.rs',
      'manual_hyphen.rs',
      'source_docs.rs',
    ]
      .map((f) => readFileSync(join(root, 'crates', 'bo-engine', 'src', f), 'utf8'))
      .join('\n');
    for (const cmd of DRAWING_QUERY_COMMANDS) expect(engine).toContain(`"${cmd}"`);
  });
});
