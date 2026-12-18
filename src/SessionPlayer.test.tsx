// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackInfo } from "./playback";
import { SessionPlayer } from "./SessionPlayer";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const audio = vi.hoisted(() => ({
	play: vi.fn(),
	pause: vi.fn(() => 123),
	dispose: vi.fn(),
	volume: 0,
}));
vi.mock("./playback", () => ({
	Playback: class {
		constructor(
			public id: number,
			public info: TrackInfo,
		) {}
		play = audio.play;
		pause = audio.pause;
		dispose = audio.dispose;
		set volume(value: number) {
			audio.volume = value;
		}
	},
}));
const call = vi.mocked(invoke);
const info = { rate: 100, channels: 1, frames: 5000, joins: [] };
beforeEach(() => {
	vi.clearAllMocks();
	call.mockResolvedValue([1, info]);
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
	fireEvent.change(screen.getByLabelText("Volume"), {
		target: { value: "0.25" },
	});
	expect(audio.volume).toBe(0.25);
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
				{ start: 0, frame: 100, end: 400, retake: true, pause: false },
				{ start: 1700, frame: 2000, end: 2300, retake: false, pause: true },
				{ start: 4500, frame: 4800, end: 5000, retake: true, pause: true },
			],
		},
	]);
	render(<SessionPlayer folder="Reading" hasClean />);
	await screen.findByText("Join 1 of 3");
}
function finish() {
	act(() => {
		audio.play.mock.calls.at(-1)?.[2]();
	});
}
it("plays one clipped preview per navigation and labels both reasons", async () => {
	await withJoins();
	expect(screen.getByText("Previous").hasAttribute("disabled")).toBe(true);
	click("Play Join");
	expect(audio.play).toHaveBeenLastCalledWith(0, 400, expect.any(Function));
	finish();
	expect(audio.play).toHaveBeenCalledOnce();
	expect(screen.getByLabelText("Play audio")).toBeTruthy();
	click("Next");
	expect(screen.getByText("Pause")).toBeTruthy();
	expect(screen.queryByText("Retake")).toBeNull();
	click("Next");
	expect(screen.getByText("Next").hasAttribute("disabled")).toBe(true);
	expect(screen.getByText("Retake")).toBeTruthy();
	expect(screen.getByText("Pause")).toBeTruthy();
	click("Previous");
	expect(audio.play).toHaveBeenLastCalledWith(1700, 2300, expect.any(Function));
});
it("reviews every join in order then returns to normal playback", async () => {
	await withJoins();
	click("Next");
	click("Review All");
	expect(screen.getByText("Join 1 of 3")).toBeTruthy();
	finish();
	finish();
	expect(screen.getByText("Join 3 of 3")).toBeTruthy();
	finish();
	expect(
		audio.play.mock.calls.slice(1).map((args) => args.slice(0, 2)),
	).toEqual([
		[0, 400],
		[1700, 2300],
		[4500, 5000],
	]);
	expect(screen.queryByText("Stop Review")).toBeNull();
	click("Play audio");
	expect(audio.play).toHaveBeenLastCalledWith(0, 5000, expect.any(Function));
});
it("pauses and resumes within review bounds and stops on request", async () => {
	await withJoins();
	click("Review All");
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
	expect(screen.queryByText("Review All")).toBeNull();
});
