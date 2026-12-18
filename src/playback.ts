import { invoke } from "@tauri-apps/api/core";

import { Stretch } from "./stretch";

export type Join = {
	start: number;
	end: number;
	frame: number;
	pause: boolean;
	retake: boolean;
	removed: number;
};
export type TrackInfo = {
	frames: number;
	channels: number;
	rate: number;
	joins: Join[];
};
type Queued = {
	release: () => void;
	finished: Promise<void>;
	source: AudioBufferSourceNode;
	start: number;
	end: number;
	when: number;
};

// Schedule only three chunks ahead, using the audio clock for both seamless
// boundaries and the playhead. A pending IPC read may outlive a seek.
export class Playback {
	private context?: AudioContext;
	private queue: Queued[] = [];
	private generation = 0;
	private cursor = 0;
	private speed = 1;
	private active?: { end: number; done: () => void };

	setSpeed(speed: number) {
		if (speed === this.speed) return;
		const active = this.active;
		// Scheduled sources must be timed again from the current source frame.
		const frame = active ? this.pause() : this.cursor;
		this.speed = speed;
		if (active) {
			if (frame >= active.end) active.done();
			else void this.play(frame, active.end, active.done);
		}
	}
	constructor(
		readonly id: number,
		readonly info: TrackInfo,
		private fail: (message: string) => void,
	) {}
	get position() {
		const now = this.context?.currentTime ?? 0;
		let frame = this.cursor;
		for (const chunk of this.queue) {
			if (now < chunk.when) break;
			frame = Math.min(
				chunk.end,
				chunk.start +
					Math.floor((now - chunk.when) * this.info.rate * this.speed),
			);
		}
		return frame;
	}
	pause() {
		this.cursor = this.position;
		this.active = undefined;
		this.generation++;
		for (const { source, release } of this.queue) {
			release();
			source.onended = null;
			source.stop();
			source.disconnect();
		}
		this.queue = [];
		return this.cursor;
	}
	dispose() {
		this.pause();
		void this.context?.close();
		void invoke("close_track", { id: this.id }).catch(() => {});
	}
	async play(start: number, end: number, done: () => void) {
		this.pause();
		this.cursor = start;
		this.active = { end, done };
		const generation = this.generation;
		const { channels, rate } = this.info;
		try {
			this.context ??= new AudioContext();
			const context = this.context;
			await context.resume();
			const stretch = new Stretch(rate, channels, this.speed);
			let next = start;
			let when = 0;
			while (generation === this.generation && next < end) {
				const data = await invoke<ArrayBuffer>("read_track", {
					id: this.id,
					start: next,
					end,
				});
				if (generation !== this.generation) return;
				const input = new Float32Array(data);
				const available = input.length / channels;
				if (
					!Number.isInteger(available) ||
					!available ||
					next + available > end
				)
					throw new Error("Invalid playback data");
				const { samples, consumed } = stretch.process(
					input,
					next + available === end,
				);
				const count = samples.length / channels;
				const buffer = context.createBuffer(channels, count, rate);
				for (let c = 0; c < channels; c++) {
					const output = buffer.getChannelData(c);
					for (let i = 0; i < count; i++) output[i] = samples[i * channels + c];
				}
				const source = context.createBufferSource();
				source.buffer = buffer;

				source.connect(context.destination);
				when = Math.max(when, context.currentTime + 0.01);
				let release!: () => void;
				const finished = new Promise<void>((resolve) => {
					release = resolve;
				});
				const chunk = {
					finished,
					release,
					source,
					start: next,
					end: next + consumed,
					when,
				};
				this.queue.push(chunk);
				next = chunk.end;

				source.onended = () => {
					if (generation !== this.generation) return;
					this.cursor = chunk.end;
					this.queue = this.queue.filter((q) => q !== chunk);
					source.disconnect();
					release();
					if (chunk.end === end) {
						this.active = undefined;
						done();
					}
				};
				source.start(when);
				when += count / rate;
				if (this.queue.length >= 3) {
					// Wait for the oldest chunk rather than draining the entire queue.
					await this.queue[0].finished;
				}
			}
		} catch (e) {
			if (generation === this.generation) {
				this.pause();
				this.fail(String(e));
			}
		}
	}
}
