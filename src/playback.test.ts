import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Playback } from "./playback";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const destination = {};
class Source {
	playbackRate = { value: 1 };
	buffer?: { getChannelData: (n: number) => Float32Array };
	start = vi.fn();
	stop = vi.fn();
	disconnect = vi.fn();
	connect = vi.fn();
	onended: (() => void) | null = null;
}
const sources: Source[] = [];
let time = 0;
class Context {
	get currentTime() {
		return time;
	}
	resume() {}
	close() {}
	destination = destination;
	createBufferSource() {
		const s = new Source();
		sources.push(s);
		return s;
	}
	createBuffer(ch: number, n: number) {
		const data = Array.from({ length: ch }, () => new Float32Array(n));
		return { getChannelData: (c: number) => data[c] };
	}
}
const info = { rate: 4, channels: 2, frames: 40, joins: [] };
beforeEach(() => {
	time = 0;
	sources.length = 0;
	vi.stubGlobal("AudioContext", Context);
	call
		.mockReset()
		.mockResolvedValue(new Float32Array([1, -1, 0.5, -0.5]).buffer);
});
afterEach(() => vi.unstubAllGlobals());

it("schedules bounded stereo chunks, routes directly to the output and cancels queued playback", async () => {
	const p = new Playback(1, info, vi.fn());
	const done = vi.fn();
	const playing = p.play(0, 40, done);
	await vi.waitFor(() => expect(sources).toHaveLength(3));
	expect(sources[1].start).toHaveBeenCalledWith(0.51);
	expect(sources[0].buffer?.getChannelData(1)).toEqual(
		new Float32Array([-1, -0.5]),
	);
	for (const source of sources)
		expect(source.connect).toHaveBeenCalledWith(destination);
	time = 0.77;
	expect(p.pause()).toBe(3);
	await playing;
	expect(call).toHaveBeenCalledTimes(3);
	expect(sources.every((s) => s.stop.mock.calls.length === 1)).toBe(true);
	expect(done).not.toHaveBeenCalled();
});
it("ignores stale reads after seeking and finishes only at the requested frame", async () => {
	let release!: (v: ArrayBuffer) => void;
	call.mockImplementationOnce(
		() =>
			new Promise<ArrayBuffer>((resolve) => {
				release = resolve;
			}),
	);
	const p = new Playback(8, info, vi.fn());
	const done = vi.fn();
	const old = p.play(0, 4, done);
	await Promise.resolve();
	await p.play(12, 14, done);
	release(new ArrayBuffer(16));
	await old;
	expect(sources).toHaveLength(1);
	expect(done).not.toHaveBeenCalled();
	sources[0].onended?.();
	expect(done).toHaveBeenCalledOnce();
	expect(p.position).toBe(14);
	p.dispose();
	expect(call).toHaveBeenLastCalledWith("close_track", { id: 8 });
});
it("stops and reports failed reads", async () => {
	call.mockRejectedValueOnce("Missing WAV");
	const fail = vi.fn();
	await new Playback(1, info, fail).play(0, 40, vi.fn());
	expect(fail).toHaveBeenCalledWith("Missing WAV");
});

it("retimes queued chunks from the current frame and retains the review endpoint", async () => {
	const p = new Playback(1, info, vi.fn());
	const done = vi.fn();
	p.setSpeed(2);
	await p.play(10, 14, done);
	expect(sources[0].playbackRate.value).toBe(1);
	expect(sources[0].buffer?.getChannelData(0)).toHaveLength(1);
	expect(sources[1].start).toHaveBeenCalledWith(0.26);
	time = 0.27;
	expect(p.position).toBe(12);
	p.setSpeed(0.1);
	await vi.waitFor(() => expect(sources).toHaveLength(3));
	expect(sources[1].stop).toHaveBeenCalledOnce();
	expect(call).toHaveBeenLastCalledWith("read_track", {
		id: 1,
		start: 12,
		end: 14,
	});
	expect(sources[2].playbackRate.value).toBe(1);
	expect(sources[2].buffer?.getChannelData(0)).toHaveLength(20);
	time = 3;
	expect(p.position).toBe(13);
	sources[2].onended?.();
	expect(done).toHaveBeenCalledOnce();
	p.setSpeed(1);
	expect(done).toHaveBeenCalledOnce();
});
