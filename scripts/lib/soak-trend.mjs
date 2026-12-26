// Verdict of the desktop memory soak (scripts/perf-desktop.mjs --soak-only).
//
// Private memory of a WebView2 process tree moves by tens of MB between two garbage
// collections, so the difference of two single samples says little: a run whose memory
// falls overall fails when its first counted sample happens to follow a collection.
// The trend is the median of the slopes between all pairs of samples (Theil–Sen), which
// single low or high samples do not move.

/** Growth over the counted part of the run above which it may be a leak. */
export const SOAK_GROWTH_MB = 32;
/** … and the rate it must have as well. */
export const SOAK_RATE_MB_PER_MIN = 1;

const median = (values) => {
  const s = [...values].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};

/**
 * @param {{ elapsedMs: number, privateMB: number }[]} samples in order of time; the first
 *   third is warm-up and not counted
 * @returns {{ growthMB: number, rateMBPerMin: number, growing: boolean }}
 */
export function soakTrend(samples) {
  const tail = samples.slice(Math.floor(samples.length / 3));
  const slopes = [];
  for (let i = 0; i < tail.length; i++) {
    for (let j = i + 1; j < tail.length; j++) {
      const minutes = (tail[j].elapsedMs - tail[i].elapsedMs) / 60000;
      if (minutes > 0) slopes.push((tail[j].privateMB - tail[i].privateMB) / minutes);
    }
  }
  if (!slopes.length) return { growthMB: 0, rateMBPerMin: 0, growing: false };
  const rateMBPerMin = median(slopes);
  const growthMB = (rateMBPerMin * (tail.at(-1).elapsedMs - tail[0].elapsedMs)) / 60000;
  return {
    growthMB,
    rateMBPerMin,
    growing: growthMB > SOAK_GROWTH_MB && rateMBPerMin > SOAK_RATE_MB_PER_MIN,
  };
}
