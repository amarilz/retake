import { expect, it } from "vitest";
import {
	advance,
	apply,
	clock,
	discardedTime,
	enabled,
	initial,
} from "./preview";

const empty = apply(initial(), "start");
it("keeps all silences and freezes the current block while paused", () => {
	const paused = apply(advance(empty, 20000), "pause");
	expect(advance(paused, 3000)).toEqual(paused);
	const resumed = advance(apply(paused, "pause"), 500);
	expect(discardedTime(apply(resumed, "retake"))).toBe(20500);
});
it("handles empty blocks and repeated extensions during pause", () => {
	const first = apply(advance(empty, 1), "checkpoint");
	const paused = apply(advance(first, 500), "pause");
	const second = apply(paused, "checkpoint");
	expect(enabled(second, "retake")).toBe(false);
	expect(apply(second, "checkpoint")).toBe(second);
	const back = apply(apply(second, "extended"), "extended");
	expect(back.retakes).toBe(2);
	expect(back.discarded).toEqual([{ start: 0, end: 501 }]);
	expect(apply(back, "extended")).toBe(back);
});
it("counts consecutive discards only once in the clean duration", () => {
	let s = empty;
	for (const ms of [100, 100]) s = apply(advance(s, ms), "checkpoint");
	for (const ms of [30, 30]) s = apply(advance(s, ms), "retake");
	s = apply(advance(s, 20), "extended");
	const stopped = apply(advance(s, 40), "stop");
	expect(stopped.retakes).toBe(3);
	expect(stopped.total - discardedTime(stopped)).toBe(140);
	expect(stopped.confirmed.at(-1)).toEqual({ start: 280, end: 320 });
	expect(apply(stopped, "start")).toEqual(empty);
});
it("keeps hours visible on long sessions", () => {
	expect(clock(3601000)).toBe("01:00:01");
	expect(clock(59999, true)).toBe("00:00:59");
});
