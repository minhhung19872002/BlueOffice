/**
 * Whether a file looks signed, so the editor verifies it on open: an OOXML
 * package with a `_xmlsignatures/` part (ZIP names are stored in clear) or a
 * PDF with a `/ByteRange`.
 */
export function looksSigned(bytes: Uint8Array): boolean {
  const head = String.fromCharCode(...bytes.subarray(0, 4));
  const needle = head.startsWith('%PDF')
    ? '/ByteRange'
    : head.startsWith('PK')
      ? '_xmlsignatures/'
      : '';
  if (!needle) return false;
  const codes = Array.from(needle, (c) => c.charCodeAt(0));
  outer: for (let i = 0; i + codes.length <= bytes.length; i++) {
    for (let j = 0; j < codes.length; j++) if (bytes[i + j] !== codes[j]) continue outer;
    return true;
  }
  return false;
}
