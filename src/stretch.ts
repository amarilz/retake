// Waveform similarity overlap-add (WSOLA). Move the input window at the
// requested speed, but copy audio inside each window at its original rate.
export class Stretch {
	private tail?: Float32Array;
	private inputFrames = 0;
	private outputFrames = 0;
	private readonly hop: number;
	private readonly overlap: number;
	private readonly search: number;
	constructor(
		private rate: number,
		private channels: number,
		private speed: number,
	) {
		this.hop = Math.max(1, Math.round(rate * 0.02));
		this.overlap = Math.round(rate * 0.012);
		this.search = Math.round(rate * 0.016);
	}

	// Leave lookahead in the file for the next read. Align non-final
	// boundaries to synthesis hops and round cumulative times to avoid drift.
	process(samples: Float32Array, final: boolean) {
		const ch = this.channels;
		const available = samples.length / ch;
		if (this.speed === 1) return { samples, consumed: available };
		const window = this.hop + this.overlap;
		const safe = available - window - this.search;
		const hops =
			Math.floor((safe + this.inputFrames) / this.speed / this.hop) -
			this.outputFrames / this.hop;
		const count =
			final || hops < 1
				? Math.max(
						1,
						Math.round((this.inputFrames + available) / this.speed) -
							this.outputFrames,
					)
				: hops * this.hop;
		const consumed =
			final || hops < 1
				? available
				: Math.round((this.outputFrames + count) * this.speed) -
					this.inputFrames;
		const output = new Float32Array(count * ch);
		for (let i = 0; i < count; i += this.hop) {
			const length = Math.min(this.hop, count - i);
			const target =
				Math.round((this.outputFrames + i) * this.speed) - this.inputFrames;
			const last = Math.max(0, available - window);
			const high = Math.min(last, target + this.search);
			const low = Math.max(0, high - this.search);
			const offset = this.tail ? this.match(samples, low, high) : 0;
			for (let j = 0; j < length; j++) {
				const blend =
					this.tail && j < this.overlap
						? 0.5 + 0.5 * Math.cos((Math.PI * j) / this.overlap)
						: 0;
				for (let c = 0; c < ch; c++) {
					const value = samples[((offset + j) % available) * ch + c];
					output[(i + j) * ch + c] = blend
						? value * (1 - blend) + (this.tail?.[j * ch + c] ?? 0) * blend
						: value;
				}
			}
			this.tail = samples.slice(
				(offset + this.hop) * ch,
				(offset + window) * ch,
			);
		}
		this.inputFrames += consumed;
		this.outputFrames += count;
		return { samples: output, consumed };
	}

	// Search at reduced resolution, then refine at single-frame precision.
	// Both stereo channels share the offset so their phase stays aligned.
	private match(samples: Float32Array, low: number, high: number) {
		const tail = this.tail;
		if (!tail || low === high) return low;
		const stride = Math.max(1, Math.floor(this.rate / 8000));
		let best = low;
		let minimum = Infinity;
		const score = (start: number) => {
			let error = 0;
			for (let i = 0; i < tail.length; i += stride * this.channels) {
				for (let c = 0; c < this.channels; c++) {
					const delta = tail[i + c] - samples[start * this.channels + i + c];
					error += delta * delta;
				}
				if (error >= minimum) return;
			}
			minimum = error;
			best = start;
		};
		for (let i = low; i <= high; i += stride) score(i);
		const coarse = best;
		for (
			let i = Math.max(low, coarse - stride + 1);
			i <= Math.min(high, coarse + stride - 1);
			i++
		)
			score(i);
		return best;
	}
}
