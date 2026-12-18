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
import { App } from "../App";
import { defaults } from "../shared/preferences";

const events = vi.hoisted(() => new EventTarget());
vi.mock("@tauri-apps/api/event", () => ({
	listen: async (name: string, handler: EventListener) => {
		events.addEventListener(name, handler);
		return () => events.removeEventListener(name, handler);
	},
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const snapshot = {
	wav: { rate: 48000, channels: 1, bits: 24, fallback: false },
	remaining_seconds: 7200,
	capacity_limit: "WAV size",
	title: "Episode",
	path: "/Music/Retake/Episode-raw.wav",
	frames: 96000,
	takes: {
		attempt_start: 48000,
		confirmed: [{ start: 0, end: 48000 }],
		rejected: [],
		retakes: 0,
	},
	discarded_frames: 0,
	last_edit: null,
	reading: {
		rate: 48000,
		channels: 1,
		elapsed_ms: 2000,
		format: "f32",
		meter: { dbfs: -12, clipping: false, waveform: [] },
	},
};
let outcome: object;
let edits: object;
let phase: string;
let closing: boolean;
let failure: boolean;
beforeEach(() => {
	outcome = { status: "saved", path: "Episode-clean.wav" };
	edits = {};
	phase = "";
	closing = false;
	failure = false;
	vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
	HTMLDialogElement.prototype.showModal = function () {
		this.open = true;
	};
	call.mockReset().mockImplementation(async (command, args) => {
		const action = (args as { action?: string })?.action;
		if (command === "export_command")
			return action === "cancel" || action === "open"
				? null
				: { status: "saved", path: "Copy.wav" };
		if (command === "load_preferences") return defaults;
		if (command === "recorder_state") return "ready";
		if (command === "list_inputs")
			return [{ id: "earpods", name: "EarPods", is_default: true }];
		if (command === "start_recording") phase = "recording";
		if (command === "edit_recording") {
			if (action === "retake")
				edits = {
					takes: {
						...snapshot.takes,
						attempt_start: 96000,
						rejected: [{ start: 48000, end: 96000 }],
						retakes: 1,
					},
					discarded_frames: 48000,
					last_edit: { sequence: 1, action, frame: 96000, discarded: 48000 },
				};
			return 1;
		}
		if (action === "pause") phase = "paused";
		if (action === "resume") phase = "recording";
		if (action === "cancel_close") closing = false;
		if (action === "stop" || action === "save_and_quit") {
			phase = "stopped";
			edits = { ...edits, export: outcome };
			if (failure) {
				phase = "";
				throw new Error("Cannot save recording");
			}
		}
		return phase ? [{ ...snapshot, ...edits, phase }, closing] : null;
	});
});
afterEach(() => {
	cleanup();
	vi.useRealTimers();
	vi.restoreAllMocks();
});
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}
// Dialog buttons become accessible only after the effect that calls
// showModal, which can run after the dialog text is already rendered.
async function press(name: string) {
	fireEvent.click(await screen.findByRole("button", { name }));
}

it("records with the selected device and acknowledges Stop only after finalization", async () => {
	render(<App />);
	await screen.findByText("EarPods · Default");
	fireEvent.change(screen.getByLabelText("Session name"), {
		target: { value: "Episode" },
	});
	click("Start Recording");
	await screen.findByText("Recording");
	expect(screen.getByText(/48 kHz · Mono · 24-bit PCM/)).toBeTruthy();
	expect(call).toHaveBeenCalledWith("start_recording", {
		id: "earpods",
		title: "Episode",
	});
	expect(screen.getByRole("button", { name: "Retake" })).toBeTruthy();
	fireEvent.keyDown(window, { key: " " });
	await screen.findByText("Paused");
	click("Resume");
	await screen.findByText("Recording");
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(screen.getByText(/Saved RAW/).textContent).toContain(snapshot.path);
	expect(screen.getByText(/Saved Clean/).textContent).toContain(
		"Episode-clean.wav",
	);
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

it("shows acknowledged edits while paused and preserves clean time after Stop", async () => {
	phase = "paused";
	render(<App />);
	await screen.findByText("Paused");
	click("Retake");
	await screen.findByText("Retake · 1.0 s discarded");
	expect(screen.getByText("00:00:01")).toBeTruthy();
	for (const name of ["Retake", "Checkpoint"])
		expect(screen.getByRole("button", { name }).hasAttribute("disabled")).toBe(
			true,
		);
	expect(
		screen.getByRole("button", { name: "Previous" }).hasAttribute("disabled"),
	).toBe(false);
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(screen.getByText("00:00:01")).toBeTruthy();
	expect(screen.getByText(/Saved RAW/).textContent).toContain("00:00:02");
	expect(screen.getByText("1")).toBeTruthy();
});

it("queues distinct shortcuts ahead of Stop even before the next progress event", async () => {
	phase = "recording";
	render(<App />);
	await screen.findByText("Recording");
	for (const key of ["d", "s", "a", "a"]) fireEvent.keyDown(window, { key });
	fireEvent.keyDown(window, { key: "a", repeat: true });
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(
		call.mock.calls.flatMap(([command, args]) => {
			const action = (args as { action?: string })?.action;
			return command === "edit_recording" || action === "stop" ? [action] : [];
		}),
	).toEqual(["checkpoint", "retake", "extended", "extended", "stop"]);
});

it("enables an attempt of one frame with no earlier checkpoints", async () => {
	phase = "paused";
	edits = {
		frames: 1,
		takes: { confirmed: [], rejected: [], attempt_start: 0, retakes: 0 },
	};
	render(<App />);
	await screen.findByText("Paused");
	for (const name of ["Retake", "Checkpoint"])
		expect(screen.getByRole("button", { name }).hasAttribute("disabled")).toBe(
			false,
		);
	expect(
		screen.getByRole("button", { name: "Previous" }).hasAttribute("disabled"),
	).toBe(true);
});

it.each([
	["Cancel", "cancel"],
	["Keep Both", "keep"],
	["Replace", "replace"],
])("resolves an existing WAV via %s", async (label, action) => {
	phase = "recording";
	outcome = { status: "conflict", path: "Test.wav" };
	render(<App />);
	await screen.findByText("Recording");
	click("Stop");
	await screen.findByText("File already exists");
	await press(label);
	await screen.findByText(
		action === "cancel" ? "Clean export cancelled" : /Saved Clean/,
	);
	expect(call).toHaveBeenCalledWith("export_command", { action });
	expect(screen.queryByRole("dialog")).toBeNull();
});
it.each([
	["Retry", "retry"],
	["Choose Destination", "choose"],
])("keeps a failed quit export available for %s", async (label, action) => {
	phase = "paused";
	closing = true;
	outcome = { status: "failed", message: "Disk full" };
	render(<App />);
	await press("Stop and Save");
	await screen.findByText("Export Failed");
	expect(screen.getByText("Disk full")).toBeTruthy();
	expect(call).not.toHaveBeenCalledWith("export_command", { action: "retry" });
	await press("Open Folder");
	await waitFor(() =>
		expect(screen.getByText(label).hasAttribute("disabled")).toBe(false),
	);
	click(label);
	await screen.findByText(/Saved Clean · Copy.wav/);
	expect(call).toHaveBeenCalledWith("export_command", { action });
});
it("keeps RAW without offering an empty export", async () => {
	phase = "recording";
	outcome = { status: "empty" };
	render(<App />);
	await screen.findByText("Recording");
	click("Stop");
	await screen.findByText("No clean audio");
	expect(screen.getByText(/Saved RAW/)).toBeTruthy();
	expect(screen.queryByText("Retry")).toBeNull();
});

it("shares the saved shortcut between live controls and the edit queue", async () => {
	phase = "recording";
	const original = call.getMockImplementation();
	call.mockImplementation(async (command, args) => {
		if (command === "load_preferences")
			return {
				...defaults,
				bindings: { ...defaults.bindings, checkpoint: "K" },
			};
		return original?.(command, args);
	});
	render(<App />);
	await screen.findByText("Recording");
	expect(
		screen
			.getByRole("button", { name: "Checkpoint" })
			.getAttribute("aria-keyshortcuts"),
	).toBe("K");
	fireEvent.keyDown(window, { key: "d" });
	fireEvent.keyDown(window, { key: "k" });
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(call.mock.calls.filter(([name]) => name === "edit_recording")).toEqual(
		[["edit_recording", { action: "checkpoint" }]],
	);
});

it("warns before capacity runs out and accepts a worker-initiated stop", async () => {
	phase = "recording";
	edits = { remaining_seconds: 90, capacity_limit: "Disk space" };
	render(<App />);
	await screen.findByText(/Disk space limit approaching/);
	expect(screen.getByText(/00:01:30 remaining/)).toBeTruthy();
	phase = "stopped";
	edits = { warning: "Recording stopped safely before the disk space limit." };
	events.dispatchEvent(
		Object.assign(new Event("recording-ended"), { payload: snapshot.path }),
	);
	events.dispatchEvent(new Event("audio-inputs-changed"));
	await screen.findByText(/Recording stopped safely/);
	expect(screen.getByText("Start Recording")).toBeTruthy();
});

it("waits for the original input and requires manual resume after reattachment", async () => {
	phase = "paused";
	edits = { input_ready: false, warning: "Input disconnected" };
	render(<App />);
	await screen.findByText(/Waiting for the original/);
	expect(
		screen.getByRole("button", { name: "Resume" }).hasAttribute("disabled"),
	).toBe(true);
	fireEvent.keyDown(window, { key: " " });
	await waitFor(() =>
		expect(call).toHaveBeenCalledWith("recording_command", {
			action: "check_input",
		}),
	);
	vi.useFakeTimers();
	const before = call.mock.calls.length;
	await act(async () => vi.advanceTimersByTimeAsync(30000));
	expect(call.mock.calls).toHaveLength(before);
	vi.useRealTimers();
	edits = { input_ready: true, warning: "Input disconnected" };
	events.dispatchEvent(new Event("audio-inputs-changed"));
	await screen.findByText(/Original input available/);
	expect(call).not.toHaveBeenCalledWith("recording_command", {
		action: "resume",
	});
	click("Resume");
	await screen.findByText("Recording");
});

it("locks navigation and ignores shortcuts while typing or unfocused", async () => {
	phase = "recording";
	render(<App />);
	await screen.findByText("Recording");
	expect(
		screen.getByRole("button", { name: "Settings" }).hasAttribute("disabled"),
	).toBe(true);
	const input = document.createElement("input");
	document.body.append(input);
	fireEvent.keyDown(input, { key: "d" });
	input.remove();
	fireEvent.blur(window);
	expect(screen.getByText(/Shortcuts inactive/)).toBeTruthy();
	fireEvent.keyDown(window, { key: "d" });
	fireEvent.focus(window);
	expect(screen.queryByText(/Shortcuts inactive/)).toBeNull();
	fireEvent.keyDown(window, { key: "d" });
	click("Stop");
	await screen.findByText(/Saved RAW/);
	expect(
		call.mock.calls.filter(([cmd]) => cmd === "edit_recording"),
	).toHaveLength(1);
	expect(
		screen.getByRole("button", { name: "Settings" }).hasAttribute("disabled"),
	).toBe(false);
});

it("handles quit requests that arrive after entering pause without a timer", async () => {
	phase = "paused";
	render(<App />);
	await screen.findByText("Paused");
	await waitFor(() =>
		expect(call).toHaveBeenCalledWith("recording_command", {
			action: "check_input",
		}),
	);
	closing = true;
	events.dispatchEvent(new Event("recording-close-requested"));
	await screen.findByRole("dialog");
	click("Continue Recording");
	await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
	expect(phase).toBe("paused");
});

it("uses pushed progress and device events without active status polling", async () => {
	phase = "recording";
	render(<App />);
	await screen.findByText("Recording");
	await waitFor(() =>
		expect(call).toHaveBeenCalledWith("recording_command", {
			action: "check_input",
		}),
	);
	vi.useFakeTimers();
	const before = call.mock.calls.length;
	await act(async () => vi.advanceTimersByTimeAsync(30000));
	expect(call.mock.calls).toHaveLength(before);
	vi.useRealTimers();
	function progress(path: string, frames: number) {
		events.dispatchEvent(
			Object.assign(new Event("recording-progress"), {
				payload: { ...snapshot, phase, path, frames },
			}),
		);
	}
	act(() => {
		progress(snapshot.path, 144000);
		progress(snapshot.path, 96000);
		progress("previous.wav", 480000);
	});
	expect(screen.getByText("00:00:03")).toBeTruthy();
	phase = "paused";
	edits = { input_ready: false, warning: "Input disconnected" };
	events.dispatchEvent(new Event("audio-inputs-changed"));
	await screen.findByText(/Waiting for the original/);
});

it("previews only kept audio and steps back one checkpoint per Previous command", async () => {
	phase = "recording";
	const confirmed = [
		{ start: 0, end: 48000 },
		{ start: 96000, end: 240000 },
	];
	const rejected = [
		{ start: 48000, end: 96000 },
		{ start: 240000, end: 288000 },
	];
	edits = {
		frames: 384000,
		takes: { confirmed, rejected, attempt_start: 288000, retakes: 2 },
		discarded_frames: 96000,
	};
	render(<App />);
	const previous = await screen.findByRole("button", { name: "Previous" });
	const button = (name: string) => screen.getByRole("button", { name });
	expect(previous.getAttribute("aria-keyshortcuts")).toBe("A");
	expect(previous.textContent).toContain("−5.0 s");
	expect(button("Retake").textContent).toContain("−2.0 s");
	expect(button("Checkpoint").textContent).toContain("Block #3");
	click("Previous");
	await waitFor(() =>
		expect(call).toHaveBeenCalledWith("edit_recording", { action: "extended" }),
	);
	function progress(sequence: number, frames: number, discarded: number) {
		const kept = confirmed.slice(0, 2 - sequence);
		const start = kept.at(-1)?.end ?? 0;
		edits = {
			frames,
			discarded_frames: frames - start,
			takes: {
				confirmed: kept,
				rejected: [{ start, end: frames }],
				attempt_start: frames,
				retakes: 2 + sequence,
			},
			last_edit: { sequence, action: "extended", frame: frames, discarded },
		};
		act(() => {
			events.dispatchEvent(
				Object.assign(new Event("recording-progress"), {
					payload: { ...snapshot, ...edits, phase },
				}),
			);
		});
	}
	progress(1, 384000, 240000);
	await screen.findByText("Previous · 5.0 s discarded");
	expect(button("Previous").textContent).toContain("−1.0 s");
	expect(button("Retake").hasAttribute("disabled")).toBe(true);
	fireEvent.keyDown(window, { key: "a" });
	await waitFor(() =>
		expect(
			call.mock.calls.filter(([cmd]) => cmd === "edit_recording"),
		).toHaveLength(2),
	);
	progress(2, 384000, 48000);
	expect(button("Previous").hasAttribute("disabled")).toBe(true);
	expect(button("Checkpoint").textContent).toContain("Block #1");
	expect(screen.getByText("Recording")).toBeTruthy();
});
