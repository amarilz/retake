import { expect, it } from "vitest";
import { Stretch } from "./stretch";

it.each([0.1, 0.7, 1, 1.3, 1.5, 2])(
	"preserves pitch and stereo alignment across reads at %sx",
	(speed) => {
		const rate = 48000;
		const hz = 173;
		const input = Float32Array.from(
			{ length: rate * 2 },
			(_, i) =>
				Math.sin((2 * Math.PI * hz * Math.floor(i / 2)) / rate) *
				(i % 2 ? -1 : 1),
		);
		const stretch = new Stretch(rate, 2, speed);
		let frames = 0;
		let crossings = 0;
		let previous = 0;
		let maxJump = 0;
		let stereoError = 0;
		for (let start = 0; start < rate; ) {
			const end = Math.min(rate, start + rate / 2);
			const { samples, consumed } = stretch.process(
				input.subarray(start * 2, end * 2),
				end === rate,
			);
			expect(consumed).toBeGreaterThan(0);
			start += consumed;
			frames += samples.length / 2;
			for (let i = 0; i < samples.length; i += 2) {
				if (previous <= 0 && samples[i] > 0) crossings++;
				maxJump = Math.max(maxJump, Math.abs(samples[i] - previous));
				stereoError = Math.max(
					stereoError,
					Math.abs(samples[i] + samples[i + 1]),
				);
				previous = samples[i];
			}
		}
		expect(frames).toBe(Math.round(rate / speed));
		expect(stereoError).toBe(0);
		expect(maxJump).toBeLessThan(0.04);
		expect(Math.abs((crossings * rate) / frames - hz)).toBeLessThanOrEqual(2);
	},
);

it("bypasses processing at normal speed and handles short final clips", () => {
	const input = new Float32Array([0.4, -0.2]);
	expect(new Stretch(44100, 1, 1).process(input, true).samples).toBe(input);
	const { samples } = new Stretch(44100, 1, 0.1).process(input, true);
	expect(samples).toHaveLength(20);
	expect(samples.every(Number.isFinite)).toBe(true);
});
