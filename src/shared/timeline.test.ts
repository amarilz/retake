import { expect, it } from "vitest";
import { blockTime, clock, emptyTimeline, enabled } from "./timeline";

it("formats elapsed time across the hour boundary", () => {
	expect(clock(3601000)).toBe("01:00:01");
	expect(clock(59999, true)).toBe("00:00:59");
});

it("allows extended retakes while paused only with confirmed audio", () => {
	const paused = {
		...emptyTimeline(),
		phase: "paused" as const,
		total: 100,
		since: 100,
	};
	expect(enabled(paused, "extended")).toBe(false);
	expect(
		enabled({ ...paused, confirmed: [{ start: 0, end: 100 }] }, "extended"),
	).toBe(true);
	expect(enabled(paused, "retake")).toBe(false);
});

it("distinguishes tiny reading blocks from empty ones and formats long narration", () => {
	expect(blockTime(0, 48000)).toBe("0.0 s");
	expect(blockTime(1, 48000)).toBe("<0.1 s");
	expect(blockTime(61000, 1000)).toBe("01:01");
	expect(blockTime(3601000, 1000)).toBe("01:00:01");
});
