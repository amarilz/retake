// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { App } from "./App";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const snapshot = {
	title: "Episode",
	path: "/Music/Retake Studio/Episode-raw.wav",
	frames: 96000,
	reading: {
		rate: 48000,
		channels: 1,
		elapsed_ms: 2000,
		format: "f32",
		meter: { dbfs: -12, clipping: false, waveform: [] },
	},
};
let phase: string;
let closing: boolean;
let failure: boolean;
beforeEach(() => {
	phase = "";
	closing = false;
	failure = false;
	vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
	HTMLDialogElement.prototype.showModal = function () {
		this.open = true;
	};
	call.mockReset().mockImplementation(async (command, args) => {
		const action = (args as { action?: string })?.action;
		if (command === "recorder_state") return "ready";
		if (command === "list_inputs")
			return [{ id: "earpods", name: "EarPods", is_default: true }];
		if (command === "start_recording") phase = "recording";
		if (action === "pause") phase = "paused";
		if (action === "resume") phase = "recording";
		if (action === "cancel_close") closing = false;
		if (action === "stop" || action === "save_and_quit") {
			phase = "stopped";
			if (failure) {
				phase = "";
				throw new Error("Cannot save recording");
			}
		}
		return phase ? [{ ...snapshot, phase }, closing] : null;
	});
});
afterEach(() => {
	cleanup();
	vi.restoreAllMocks();
});
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}

it("records with the selected device and acknowledges Stop only after finalization", async () => {
	render(<App />);
	await screen.findByText("EarPods · Default");
	fireEvent.change(screen.getByLabelText("Session name"), {
		target: { value: "Episode" },
	});
	click("Start Recording");
	await screen.findByText("RAW Duration");
	expect(call).toHaveBeenCalledWith("start_recording", {
		id: "earpods",
		title: "Episode",
	});
	expect(screen.queryByText("Retake")).toBeNull();
	fireEvent.keyDown(window, { key: " " });
	await screen.findByText("Paused");
	click("Resume");
	await screen.findByText("Recording");
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(screen.getByText(/Saved RAW/).textContent).toContain(snapshot.path);
});

it.each(["recording", "paused"])(
	"dismisses a quit request without changing %s",
	async (initial) => {
		phase = initial;
		closing = true;
		render(<App />);
		await screen.findByRole("dialog");
		fireEvent.keyDown(window, { key: " " });
		click("Continue Recording");
		await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
		expect(phase).toBe(initial);
		expect(screen.getByText("00:00:02")).toBeTruthy();
		expect(call).not.toHaveBeenCalledWith("recording_command", {
			action: "stop",
		});
	},
);

it("reports a failed save without claiming success", async () => {
	phase = "paused";
	closing = true;
	failure = true;
	render(<App />);
	await screen.findByRole("dialog");
	click("Stop and Save");
	await screen.findByText(/Cannot save recording/);
	expect(screen.queryByText(/Saved RAW/)).toBeNull();
	expect(call).toHaveBeenCalledWith("recording_command", {
		action: "save_and_quit",
	});
});
