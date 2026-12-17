import { expect, it, vi } from "vitest";
import { initial } from "./preview";
import { paintTimeline, paintWave } from "./Signal";

function context() {
	const fillRect = vi.fn();
	return { ctx: { fillRect } as unknown as CanvasRenderingContext2D, fillRect };
}
it("renders proportional discarded intervals, checkpoints and cursor", () => {
	const { ctx, fillRect } = context();
	paintTimeline(ctx, 200, 20, {
		...initial(),
		total: 1000,
		confirmed: [{ start: 0, end: 250 }],
		discarded: [{ start: 250, end: 750 }],
	});
	expect(fillRect.mock.calls).toEqual([
		[0, 6, 200, 8],
		[50, 6, 100, 8],
		[50, 1, 2, 18],
		[198, 0, 2, 20],
	]);
});
it("draws an empty timeline without a phantom cursor", () => {
	const { ctx, fillRect } = context();
	paintTimeline(ctx, 520, 20, initial());
	expect(fillRect).toHaveBeenCalledTimes(1);
});
it("keeps the waveform stable while paused and scrolls on advance", () => {
	function frame(t: number) {
		const { ctx, fillRect } = context();
		paintWave(ctx, 700, 80, t);
		return fillRect.mock.calls;
	}
	expect(frame(50)).toEqual(frame(50));
	expect(frame(50)).not.toEqual(frame(100));
});
it("right-aligns live peaks and leaves a silent input flat", () => {
	const { ctx, fillRect } = context();
	paintWave(ctx, 600, 100, 0, [
		[-0.5, 1],
		[0, 0],
	]);
	expect(fillRect.mock.calls.slice(-2)).toEqual([
		[598, 0, 1, 75],
		[599, 50, 1, 1],
	]);
});
