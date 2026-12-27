/**
 * The clock of `NOW()` and `TODAY()`: milliseconds from 1970-01-01 00:00 on the local clock to
 * the local time. `Date.now()` counts in UTC, where the day changes at another hour.
 */
export function localNow(at: Date = new Date()): number {
  return at.getTime() - at.getTimezoneOffset() * 60_000;
}
