// Waits for a helper process of a test to answer, and says at once why it did not.

/** Collects the last lines of a child's piped output. */
export function outputTail(child, lines = 30) {
  let text = '';
  const add = (chunk) => {
    text = (text + chunk).split('\n').slice(-lines).join('\n');
  };
  child.stdout?.setEncoding('utf8').on('data', add);
  child.stderr?.setEncoding('utf8').on('data', add);
  return () => text.trim();
}

/**
 * Resolves when `ready()` answers true. Rejects as soon as `child` ends (with the end of its
 * output) or after `timeoutMs`.
 */
export async function childReady(child, ready, what, timeoutMs) {
  const tail = outputTail(child);
  let ended = null;
  child.once('error', (e) => (ended ??= String(e)));
  // `close`, not `exit`: its output has been read by then.
  child.once('close', (code, signal) => (ended ??= `exit code ${code ?? signal}`));
  const end = Date.now() + timeoutMs;
  let last;
  while (Date.now() < end) {
    if (ended) throw new Error(`${what} stopped (${ended}):\n${tail()}`);
    try {
      last = await ready();
      if (last) return;
    } catch (e) {
      last = e;
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`timed out waiting for ${what}: ${last}\n${tail()}`);
}
