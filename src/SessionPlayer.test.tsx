// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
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
