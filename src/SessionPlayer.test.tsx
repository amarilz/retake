// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackInfo } from "./playback";
import { SessionPlayer } from "./SessionPlayer";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const audio = vi.hoisted(() => ({
	position: 0,
	play: vi.fn(),
	setSpeed: vi.fn(),
	pause: vi.fn(() => 123),
	dispose: vi.fn(),
}));
vi.mock("./playback", () => ({
	Playback: class {
		constructor(
			public id: number,
			public info: TrackInfo,
		) {}
		get position() {
			return audio.position;
		}
		play = audio.play;
		setSpeed = audio.setSpeed;
		pause = audio.pause;
		dispose = audio.dispose;
	},
}));
const call = vi.mocked(invoke);
const info = { rate: 100, channels: 1, frames: 5000, joins: [] };
beforeEach(() => {
	vi.clearAllMocks();
	audio.position = 0;
	call.mockImplementation(async (command) =>
		command === "review_waveforms"
			? { before: [0.5], cut: [0.3], after: [0.8] }
			: [1, info],
	);
});
afterEach(cleanup);
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}
it("switches tracks, seeks, pauses and releases the active player", async () => {
	const view = render(<SessionPlayer folder="Reading" hasClean />);
	await screen.findByLabelText("Seek");
	expect(call).toHaveBeenCalledWith("open_track", {
		folder: "Reading",
		clean: true,
	});
	expect(screen.queryByLabelText("Volume")).toBeNull();
	click("Play audio");
	fireEvent.change(screen.getByLabelText("Seek"), {
		target: { value: "2500" },
	});
	expect(audio.play).toHaveBeenLastCalledWith(2500, 5000, expect.any(Function));
	click("Pause audio");
	click("Play audio");
	expect(audio.play).toHaveBeenLastCalledWith(123, 5000, expect.any(Function));
	click("RAW");
	await screen.findByLabelText("Seek");
	expect(call).toHaveBeenLastCalledWith("open_track", {
		folder: "Reading",
		clean: false,
	});
	expect(audio.dispose).toHaveBeenCalledOnce();
	view.unmount();
	expect(audio.dispose).toHaveBeenCalledTimes(2);
});
it("offers RAW only and reports unavailable audio", async () => {
	call.mockRejectedValueOnce("Missing WAV");
	render(<SessionPlayer folder="Empty" hasClean={false} />);
	await screen.findByText("Missing WAV");
	expect(screen.getByText("Clean").hasAttribute("disabled")).toBe(true);
	expect(call).toHaveBeenCalledWith("open_track", {
		folder: "Empty",
		clean: false,
	});
});

async function withJoins() {
	call.mockResolvedValueOnce([
		7,
		{
			...info,
			joins: [
				{
					start: 0,
					frame: 100,
					end: 400,
					retake: true,
					pause: false,
					removed: 420,
				},
				{
					start: 1700,
					frame: 2000,
					end: 2300,
					retake: false,
					pause: true,
					removed: 0,
				},
				{
					start: 4500,
					frame: 4800,
					end: 5000,
					retake: true,
					pause: true,
					removed: 100,
				},
			],
		},
	]);
	render(<SessionPlayer folder="Reading" hasClean />);
	await screen.findByRole("button", { name: "Review" });
}
function finish() {
	act(() => {
		audio.play.mock.calls.at(-1)?.[2]();
	});
}
it("starts from one Review button and navigates to joins without counting skipped clips", async () => {
	await withJoins();
	expect(screen.queryByText("Play Join")).toBeNull();
	expect(screen.queryByText("Review All")).toBeNull();
	expect(screen.queryByText("Previous")).toBeNull();
	click("Review");
	expect(screen.getByText("Previous").hasAttribute("disabled")).toBe(true);
	expect(screen.getByText("· 4.2 s removed")).toBeTruthy();
	expect(audio.play).toHaveBeenLastCalledWith(0, 400, expect.any(Function));
	click("Next");
	expect(screen.getByText("Pause")).toBeTruthy();
	expect(screen.queryByText(/removed/)).toBeNull();
	expect(screen.getByText("0 reviewed · 0%")).toBeTruthy();
	click("Next");
	expect(screen.getByText("Next").hasAttribute("disabled")).toBe(true);
	expect(screen.getByText("Retake + Pause")).toBeTruthy();
	click("Previous");
	expect(audio.play).toHaveBeenLastCalledWith(1700, 2300, expect.any(Function));
	click("Join 1 · 00:00:01");
	finish();
	expect(screen.getByText("1 reviewed · 33%")).toBeTruthy();
	expect(
		screen.getByRole("button", { name: /Join 1 .* Reviewed/ }),
	).toBeTruthy();
});
it("reviews every join in order then returns to normal playback", async () => {
	await withJoins();
	click("Review");
	expect(screen.getByText("Join 1 of 3")).toBeTruthy();
	finish();
	finish();
	expect(screen.getByText("Join 3 of 3")).toBeTruthy();
	finish();
	expect(audio.play.mock.calls.map((args) => args.slice(0, 2))).toEqual([
		[0, 400],
		[1700, 2300],
		[4500, 5000],
	]);
	expect(screen.queryByText("Stop Review")).toBeNull();
	expect(screen.getByText("3 of 3 joins reviewed")).toBeTruthy();
	click("Play audio");
	expect(audio.play).toHaveBeenLastCalledWith(0, 5000, expect.any(Function));
});
it("pauses and resumes within review bounds and stops on request", async () => {
	await withJoins();
	click("Review");
	click("Pause audio");
	click("Play audio");
	expect(audio.play).toHaveBeenLastCalledWith(123, 400, expect.any(Function));
	click("Stop Review");
	expect(audio.pause).toHaveBeenCalledTimes(2);
	expect(screen.queryByText("Stop Review")).toBeNull();
	click("Play audio");
	expect(audio.play).toHaveBeenLastCalledWith(123, 5000, expect.any(Function));
});
it("hides preview controls when the Clean render has no joins", async () => {
	render(<SessionPlayer folder="Unedited" hasClean />);
	await screen.findByText("No joins to review");
	expect(screen.queryByRole("button", { name: "Review" })).toBeNull();
	expect(screen.queryByText("Review All")).toBeNull();
});

it("defaults to normal speed and keeps the selected speed across tracks", async () => {
	render(<SessionPlayer folder="Reading" hasClean />);
	await screen.findByLabelText("Seek");
	const slider = screen.getByRole("slider", {
		name: "Playback speed",
	}) as HTMLInputElement;
	expect([slider.min, slider.max, slider.step, slider.value]).toEqual([
		"0.1",
		"2",
		"0.1",
		"1",
	]);
	// setSpeed runs in a passive effect that can follow the first render.
	await waitFor(() => expect(audio.setSpeed).toHaveBeenLastCalledWith(1));
	click("Play audio");
	fireEvent.change(slider, { target: { value: "1.5" } });
	expect(screen.getByText("1.5×")).toBeTruthy();
	expect(audio.setSpeed).toHaveBeenLastCalledWith(1.5);
	audio.setSpeed.mockClear();
	click("RAW");
	// The Seek slider of the previous track stays mounted until open_track
	// resolves, so wait for the new player instead.
	await waitFor(() => expect(audio.setSpeed).toHaveBeenCalledWith(1.5));
});

it("jumps over the red RAW reference at the Clean frame and follows playback speed", async () => {
	await withJoins();
	let tick: FrameRequestCallback = () => {};
	const raf = vi
		.spyOn(window, "requestAnimationFrame")
		.mockImplementation((cb) => {
			tick = cb;
			return 1;
		});
	try {
		click("Review");
		await act(async () => {});
		expect(call).toHaveBeenCalledWith("review_waveforms", { id: 7, index: 0 });
		expect(
			screen.getByText("Skipped").parentElement?.querySelector("path"),
		).toBeTruthy();
		expect(screen.getByText("Join in 1.0 s")).toBeTruthy();
		fireEvent.change(screen.getByLabelText("Playback speed"), {
			target: { value: "2" },
		});
		expect(screen.getByText("Join in 0.5 s")).toBeTruthy();
		const head = document.querySelector<HTMLElement>(".join-playhead");
		const advance = (frame: number) =>
			act(() => {
				audio.position = frame;
				tick(0);
			});
		advance(99);
		expect(Number.parseFloat(head?.style.left ?? "")).toBeLessThan(38);
		advance(100);
		expect(head?.style.left).toBe("62%");
		expect(screen.getByText("JOIN")).toBeTruthy();
		advance(200);
		expect(screen.getByText("After join")).toBeTruthy();
		click("Next");
		expect(screen.queryByText("Skipped")).toBeNull();
		advance(2000);
		expect(
			document.querySelector<HTMLElement>(".join-playhead")?.style.left,
		).toBe("50%");
		expect(audio.play).toHaveBeenLastCalledWith(
			1700,
			2300,
			expect.any(Function),
		);
	} finally {
		raf.mockRestore();
	}
});

it("ignores late waveform responses and keeps Clean playback available on a read error", async () => {
	await withJoins();
	let resolve!: (value: unknown) => void;
	call.mockReturnValueOnce(
		new Promise((done) => {
			resolve = done;
		}),
	);
	click("Review");
	call.mockRejectedValueOnce("Unavailable");
	click("Next");
	await screen.findByText(/Waveform unavailable/);
	await act(async () => resolve({ before: [1], cut: [1], after: [1] }));
	expect(screen.getByText(/Waveform unavailable/)).toBeTruthy();
	expect(screen.getByText("Join 2 of 3")).toBeTruthy();
	expect(screen.getByRole("button", { name: "Pause audio" })).toBeTruthy();
	click("Stop Review");
	expect(screen.getByLabelText("Seek")).toBeTruthy();
});
