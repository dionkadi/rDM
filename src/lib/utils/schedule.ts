import type { BandwidthSchedule } from "../types";

/** Minutes since local midnight (0..1439), clamped to a valid day. */
export function minuteOfDay(time: [number, number]): number {
  return Math.max(0, Math.min(1440, Math.round(time[0]) * 60 + Math.round(time[1])));
}

export function currentMinuteOfDay(now: Date = new Date()): number {
  return now.getHours() * 60 + now.getMinutes();
}

/** Does a window cover the given local minute? Mirrors the engine:
 *  half-open `[start, end)`, wraps midnight, `start == end` = full day. */
export function scheduleCovers(schedule: BandwidthSchedule, minute: number): boolean {
  const start = minuteOfDay(schedule.start);
  const end = minuteOfDay(schedule.end);
  const m = Math.max(0, Math.min(1439, Math.round(minute)));
  if (start === end) return true;
  if (start < end) return m >= start && m < end;
  return m >= start || m < end;
}

/**
 * Effective global cap at a local minute-of-day. Mirrors the engine:
 * no active window → the base global cap; active windows override it,
 * the strictest `limit` wins, and all-unlimited active windows mean
 * "unlimited" (null) even when the base cap is set.
 */
export function effectiveGlobalLimit(
  base: number | null,
  schedules: BandwidthSchedule[],
  minute: number,
): number | null {
  const active = schedules.filter((s) => scheduleCovers(s, minute));
  if (active.length === 0) return base;
  const caps = active
    .map((s) => s.limit)
    .filter((limit): limit is number => limit != null && limit > 0);
  return caps.length > 0 ? Math.min(...caps) : null;
}
