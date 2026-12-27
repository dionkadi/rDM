import test from "node:test";
import assert from "node:assert/strict";
import {
  effectiveGlobalLimit,
  minuteOfDay,
  scheduleCovers,
} from "../src/lib/utils/schedule.ts";

test("minuteOfDay clamps and converts hour/minute pairs", () => {
  assert.equal(minuteOfDay([0, 0]), 0);
  assert.equal(minuteOfDay([24, 0]), 1440);
  assert.equal(minuteOfDay([18, 30]), 1110);
  assert.equal(minuteOfDay([30, 0]), 1440);
});

test("scheduleCovers is half-open, wraps midnight and treats equal ends as all day", () => {
  const evening = { start: [18, 0], end: [24, 0], limit: 100 };
  assert.equal(scheduleCovers(evening, 17 * 60 + 59), false);
  assert.equal(scheduleCovers(evening, 18 * 60), true);
  assert.equal(scheduleCovers(evening, 23 * 60 + 59), true);
  assert.equal(scheduleCovers(evening, 0), false);

  const night = { start: [22, 0], end: [6, 0], limit: 50 };
  assert.equal(scheduleCovers(night, 23 * 60), true);
  assert.equal(scheduleCovers(night, 5 * 60 + 59), true);
  assert.equal(scheduleCovers(night, 6 * 60), false);
  assert.equal(scheduleCovers(night, 12 * 60), false);

  const allDay = { start: [7, 0], end: [7, 0], limit: 10 };
  assert.equal(scheduleCovers(allDay, 0), true);
  assert.equal(scheduleCovers(allDay, 23 * 60 + 59), true);
});

test("effectiveGlobalLimit falls back, uses the strictest active cap, and honors unlimited windows", () => {
  const schedules = [
    { start: [18, 0], end: [24, 0], limit: 100 },
    { start: [22, 0], end: [6, 0], limit: 50 },
    { start: [0, 0], end: [9, 0], limit: null },
  ];
  assert.equal(effectiveGlobalLimit(777, schedules, 12 * 60), 777, "gap keeps base");
  assert.equal(effectiveGlobalLimit(777, schedules, 18 * 60), 100);
  assert.equal(effectiveGlobalLimit(777, schedules, 23 * 60), 50, "overlap → strictest");
  assert.equal(effectiveGlobalLimit(777, schedules, 5 * 60), 50);
  assert.equal(effectiveGlobalLimit(777, schedules, 8 * 60), null, "only unlimited window");
  assert.equal(effectiveGlobalLimit(777, [], 8 * 60), 777, "no schedules → base");
});
