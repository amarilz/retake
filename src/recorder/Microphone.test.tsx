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
function changed() {
	events.dispatchEvent(new Event("audio-inputs-changed"));
}
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const reading = {
	channels: 1,
	rate: 44100,
	format: "f32",
	elapsed_ms: 3000,
	complete: true,
	meter: { dbfs: -12, clipping: true, waveform: [[-1, 0.2]] },
};
beforeEach(() => {
	vi.stubGlobal(
		"AudioContext",
		class {
			resume = vi.fn();
			close = vi.fn();
		},
	);
	vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
	call.mockReset().mockImplementation(async (cmd) => {
		if (cmd === "recorder_state") return "ready";
		if (cmd === "load_preferences") return defaults;
		if (cmd === "list_inputs")
			return [
				{ id: "1", name: "Built-in", is_default: false },
				{ id: "2", name: "External", is_default: true },
			];
		return null;
	});
});
afterEach(() => {
	cleanup();
	vi.useRealTimers();
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});
async function open() {
	render(<App />);
	await screen.findByText("External · Default");
}
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}
const fail = (reason: unknown) => ({ fail: reason });
// Queue answers per command, so background calls such as list_inputs or
// stop_monitor never consume a value meant for another command.
function answer(responses: Record<string, unknown[]>) {
	const fallback = call.getMockImplementation();
	call.mockImplementation(async (cmd, args) => {
		const queue = responses[cmd];
		if (!queue?.length) return fallback?.(cmd, args);
		const next = queue.shift();
		if (next && typeof next === "object" && "fail" in next) throw next.fail;
		return next;
	});
}

it("shows live levels during the three-second test and cancels without a clip", async () => {
	await open();
	const select = screen.getByLabelText("Microphone") as HTMLSelectElement;
	expect(select.value).toBe("");
	expect(select.selectedOptions[0].textContent).toBe(
		"System default · External",
	);
	fireEvent.change(select, { target: { value: "1" } });
	answer({
		start_monitor: [undefined],
		read_monitor: [{ ...reading, elapsed_ms: 0, complete: false }],
	});
	expect(screen.queryByRole("button", { name: "Monitor" })).toBeNull();
	click("Test Microphone");
	await screen.findByText("CLIP");
	expect(call).toHaveBeenCalledWith("start_monitor", { id: "1" });
	expect(screen.getByText("44100 Hz · 1 ch · f32")).toBeTruthy();
	expect(screen.getByText("-12 dBFS")).toBeTruthy();
	expect(screen.getByText("Test · 3s")).toBeTruthy();
	click("Cancel");
	await screen.findByText("Microphone off");
	expect(call).toHaveBeenCalledWith("stop_monitor");
	expect(call).not.toHaveBeenCalledWith("finish_test");
});
it("handles permission denial without reading input", async () => {
	await open();
	answer({ start_monitor: [fail("Access denied")] });
	click("Test Microphone");
	expect((await screen.findByRole("alert")).textContent).toBe("Access denied");
	expect(call).not.toHaveBeenCalledWith("read_monitor");
});
it("releases the worker on input loss", async () => {
	await open();
	answer({ start_monitor: [undefined], read_monitor: [fail("Disconnected")] });
	expect(screen.queryByRole("button", { name: "Monitor" })).toBeNull();
	click("Test Microphone");
	await screen.findByText("Disconnected");
	expect(call).toHaveBeenCalledWith("stop_monitor");
});
it("automatically plays a temporary clip once and closes the audio context", async () => {
	await open();
	const data = new ArrayBuffer(16);
	const close = vi.fn();
	const start = vi.fn();
	const source = { connect: vi.fn(), start, onended: () => {} };
	const decode = vi.fn();
	vi.stubGlobal(
		"AudioContext",
		class {
			resume = vi.fn();
			decodeAudioData = decode;
			createBufferSource = () => source;
			close = close;
		},
	);
	answer({
		start_monitor: [undefined],
		read_monitor: [reading],
		finish_test: [data],
	});
	click("Test Microphone");
	await screen.findByText("Stop Playback");
	expect(call).toHaveBeenCalledWith("start_monitor", { id: "2" });
	expect(screen.queryByText("Play Test")).toBeNull();
	await waitFor(() => expect(start).toHaveBeenCalledOnce());
	expect(decode).toHaveBeenCalledWith(data);
	act(() => source.onended());
	expect(close).toHaveBeenCalledOnce();
	expect(screen.queryByText("Play Test")).toBeNull();
	expect(screen.getByText("Microphone off")).toBeTruthy();
});
it("ignores stale readings after cancellation", async () => {
	await open();
	let resolve!: (value: typeof reading) => void;
	const pending = new Promise<typeof reading>((done) => {
		resolve = done;
	});
	answer({ start_monitor: [undefined], read_monitor: [pending] });
	click("Test Microphone");
	await screen.findByText("Cancel");
	click("Cancel");
	await act(async () => resolve(reading));
	expect(call).not.toHaveBeenCalledWith("finish_test");
	expect(screen.getByText("Test Microphone")).toBeTruthy();
});

it("stops automatic playback even if decoding is still pending", async () => {
	await open();
	let finish!: () => void;
	const pending = new Promise<void>((resolve) => {
		finish = resolve;
	});
	const close = vi.fn();
	const create = vi.fn();
	vi.stubGlobal(
		"AudioContext",
		class {
			resume = vi.fn();
			close = close;
			decodeAudioData = () => pending;
			createBufferSource = create;
		},
	);
	answer({
		start_monitor: [undefined],
		read_monitor: [reading],
		finish_test: [new ArrayBuffer(16)],
	});
	click("Test Microphone");
	await screen.findByText("Stop Playback");
	click("Stop Playback");
	await act(async () => finish());
	expect(create).not.toHaveBeenCalled();
	expect(close).toHaveBeenCalledOnce();
	expect(screen.getByText("Microphone off")).toBeTruthy();
});
it("keeps test controls disabled when no devices are available", async () => {
	await open();
	answer({ list_inputs: [[]] });
	expect(
		screen.queryByRole("button", { name: "Refresh microphones" }),
	).toBeNull();
	changed();
	await screen.findByText("No microphone found");
	const test = screen.getByRole("button", {
		name: "Test Microphone",
	}) as HTMLButtonElement;
	expect(test.disabled).toBe(true);
});

it("keeps the chosen input usable when saving fails", async () => {
	await open();
	answer({ save_preferences: [fail("Read only")] });
	fireEvent.change(screen.getByLabelText("Microphone"), {
		target: { value: "1" },
	});
	await screen.findByText(/Microphone selected but could not be saved/);
	expect((screen.getByLabelText("Microphone") as HTMLSelectElement).value).toBe(
		"1",
	);
});

it("restores a pinned microphone on launch and can return to the system default", async () => {
	let saved = defaults;
	call.mockReset().mockImplementation(async (cmd, args) => {
		if (cmd === "recorder_state") return "ready";
		if (cmd === "load_preferences") return saved;
		if (cmd === "list_inputs")
			return [
				{ id: "1", name: "Internal", is_default: true },
				{ id: "2", name: "External" },
			];
		if (cmd === "save_preferences")
			saved = (args as { preferences: typeof defaults }).preferences;
		return null;
	});
	const view = render(<App />);
	await screen.findByText("External");
	fireEvent.change(screen.getByLabelText("Microphone"), {
		target: { value: "2" },
	});
	await waitFor(() => expect(saved.device).toBe("2"));
	view.unmount();
	render(<App />);
	await screen.findByText("External");
	const select = screen.getByLabelText("Microphone") as HTMLSelectElement;
	expect(select.value).toBe("2");
	fireEvent.change(select, { target: { value: "" } });
	await waitFor(() => expect(saved.device).toBe(""));
	expect(select.selectedOptions[0].textContent).toBe(
		"System default · Internal",
	);
});

it("updates the system default on device changes without opening the microphone", async () => {
	await open();
	answer({ list_inputs: [[{ id: "usb", name: "USB", is_default: true }]] });
	changed();
	await screen.findByText("System default · USB");
	expect(screen.queryByText("External · Default")).toBeNull();
	expect(
		call.mock.calls.every(
			([cmd]) => cmd !== "start_monitor" && cmd !== "start_recording",
		),
	).toBe(true);
});

it("detects removal and reconnection of a pinned input on native events", async () => {
	await open();
	fireEvent.change(screen.getByLabelText("Microphone"), {
		target: { value: "1" },
	});
	await waitFor(() =>
		expect(
			(screen.getByLabelText("Microphone") as HTMLSelectElement).disabled,
		).toBe(false),
	);
	vi.useFakeTimers();
	answer({ list_inputs: [[{ id: "2", name: "External", is_default: true }]] });
	await act(async () => changed());
	expect(screen.getByText("Selected microphone unavailable")).toBeTruthy();
	expect(
		screen
			.getByRole("button", { name: "Start Recording" })
			.hasAttribute("disabled"),
	).toBe(true);
	const scans = () =>
		call.mock.calls.filter(([cmd]) => cmd === "list_inputs").length;
	const before = scans();
	await act(async () => {
		fireEvent.focus(window);
		await vi.advanceTimersByTimeAsync(30000);
	});
	expect(scans()).toBe(before);
	await act(async () => changed());
	expect((screen.getByLabelText("Microphone") as HTMLSelectElement).value).toBe(
		"1",
	);
	expect(screen.queryByText("Selected microphone unavailable")).toBeNull();
});

it("ignores stale input lists when device changes overlap", async () => {
	await open();
	let resolve!: (devices: unknown[]) => void;
	answer({
		list_inputs: [
			new Promise<unknown[]>((done) => {
				resolve = done;
			}),
			[{ id: "usb", name: "USB", is_default: true }],
		],
	});
	changed();
	changed();
	await screen.findByText("System default · USB");
	await act(async () => resolve([]));
	expect(screen.getByText("System default · USB")).toBeTruthy();
});
