/** What the bar over the slides says of an opened `.ppt` (`DocInfo.lost`, keys of `legacy.lost`). */
export function lostText(
  lost: readonly string[],
  t: (key: string, opts?: Record<string, unknown>) => string,
): string {
  const parts = lost.filter((k) => k !== 'pptRecovered');
  const lines: string[] = [];
  // The file is damaged: first, as it is about all slides.
  if (parts.length < lost.length) lines.push(t('legacy.lost.pptRecovered'));
  if (parts.length > 0) {
    const names = parts.map((k) => t(`legacy.lost.${k}`)).join(', ');
    lines.push(t('legacy.lost.pptNotice', { parts: names }));
  }
  return lines.join(' ');
}
