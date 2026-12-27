import { describe, expect, it } from "vitest";
import type { BandwidthSchedule } from "../types";
import { effectiveGlobalLimit, minuteOfDay, scheduleCovers } from "./schedule";

describe("bandwidth schedule helpers", () => {
  it("minuteOfDay clamps and converts hour/minute pairs", () => {
    expect(minuteOfDay([0, 0])).toBe(0);
    expect(minuteOfDay([24, 0])).toBe(1440);
    expect(minuteOfDay([18, 30])).toBe(1110);
    expect(minuteOfDay([30, 0])).toBe(1440);
  });

  it("scheduleCovers is half-open, wraps midnight and treats equal ends as all day", () => {
    const evening: BandwidthSchedule = { start: [18, 0], end: [24, 0], limit: 100 };
    expect(scheduleCovers(evening, 17 * 60 + 59)).toBe(false);
    expect(scheduleCovers(evening, 18 * 60)).toBe(true);
    expect(scheduleCovers(evening, 23 * 60 + 59)).toBe(true);
    expect(scheduleCovers(evening, 0)).toBe(false);

    const night: BandwidthSchedule = { start: [22, 0], end: [6, 0], limit: 50 };
    expect(scheduleCovers(night, 23 * 60)).toBe(true);
    expect(scheduleCovers(night, 5 * 60 + 59)).toBe(true);
    expect(scheduleCovers(night, 6 * 60)).toBe(false);
    expect(scheduleCovers(night, 12 * 60)).toBe(false);

    const allDay: BandwidthSchedule = { start: [7, 0], end: [7, 0], limit: 10 };
    expect(scheduleCovers(allDay, 0)).toBe(true);
    expect(scheduleCovers(allDay, 23 * 60 + 59)).toBe(true);
  });

  it("effectiveGlobalLimit falls back, uses the strictest active cap, and honors unlimited windows", () => {
    const schedules: BandwidthSchedule[] = [
      { start: [18, 0], end: [24, 0], limit: 100 },
      { start: [22, 0], end: [6, 0], limit: 50 },
      { start: [0, 0], end: [9, 0], limit: null },
    ];
    expect(effectiveGlobalLimit(777, schedules, 12 * 60)).toBe(777);
    expect(effectiveGlobalLimit(777, schedules, 18 * 60)).toBe(100);
    expect(effectiveGlobalLimit(777, schedules, 23 * 60)).toBe(50);
    expect(effectiveGlobalLimit(777, schedules, 5 * 60)).toBe(50);
    expect(effectiveGlobalLimit(777, schedules, 8 * 60)).toBeNull();
    expect(effectiveGlobalLimit(777, [], 8 * 60)).toBe(777);
  });
});
