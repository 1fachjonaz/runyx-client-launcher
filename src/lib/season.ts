// Dates (German time). The winter look of the Winter Update 2026 ends on 27 December 2026.
// The beta has no fixed end date any more (Runyx Client, 27 December 2026), so there is no beta countdown.
export const WINTER_ENDS = Date.parse("2026-12-27T00:00:00+01:00");

export function winterOver(now = Date.now()): boolean {
  return now >= WINTER_ENDS;
}
