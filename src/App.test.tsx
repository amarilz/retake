// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import version from "../VERSION?raw";
import { App } from "./App";
import { defaults } from "./preferences";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
HTMLCanvasElement.prototype.getContext = vi.fn(() => null);
afterEach(() => {
	cleanup();
	vi.useRealTimers();
	vi.restoreAllMocks();
});

it("waits for the desktop command before reporting readiness", async () => {
	vi.mocked(invoke)
		.mockResolvedValueOnce("ready")
		.mockResolvedValueOnce(defaults)
		.mockResolvedValueOnce([]);
	render(<App />);
	const brand = screen.getByText("Retake", { selector: "strong" });
	expect(brand.querySelector("small")?.textContent).toBe(`V${version.trim()}`);
	expect(screen.getByRole("status").textContent).toBe("Connecting…");
	expect(invoke).toHaveBeenCalledWith("recorder_state");
	await screen.findByText("Ready");
});

it("reports a missing desktop connection", async () => {
	vi.mocked(invoke).mockRejectedValueOnce(new Error("Unavailable"));
	render(<App />);
	await screen.findByText("Recorder unavailable");
});

async function ready() {
	vi.mocked(invoke)
		.mockResolvedValueOnce("ready")
		.mockResolvedValueOnce(defaults)
		.mockResolvedValueOnce([]);
	render(<App />);
	await screen.findByText("Ready");
	vi.useFakeTimers();
}
function button(name: string) {
	return screen.getByRole("button", { name }) as HTMLButtonElement;
}
function click(label: string) {
	fireEvent.click(button(label));
}
function tick(ms: number) {
	act(() => {
		vi.advanceTimersByTime(ms);
	});
}

it("retains the title across navigation and locks other pages until Stop", async () => {
	await ready();
	fireEvent.change(screen.getByLabelText("Session name"), {
		target: { value: "Episode 1" },
	});
	vi.mocked(invoke).mockResolvedValueOnce([]);
	click("Sessions");
	click("Back to Recorder");
	click("Try Controls");
	expect(screen.getByRole("heading").textContent).toBe("Episode 1");
	expect(button("Sessions").disabled).toBe(true);
	expect(button("Extended Retake").disabled).toBe(true);
	tick(1200);
	click("Pause");
	expect(button("Settings").disabled).toBe(true);
	click("Checkpoint");
	expect(button("Checkpoint").disabled).toBe(true);
	expect(button("Retake").disabled).toBe(true);
	expect(button("Extended Retake").disabled).toBe(false);
	click("Extended Retake");
	expect(screen.getByText("00:00:00")).toBeTruthy();
	click("Stop");
	expect(button("Settings").disabled).toBe(false);
});
it("updates both canvases and feedback alongside the timer", async () => {
	await ready();
	expect(document.querySelectorAll("canvas")).toHaveLength(2);
	click("Try Controls");
	tick(2000);
	expect(screen.getByText("00:00:02")).toBeTruthy();
	click("Retake");
	expect(screen.getByText("Retake · 2.0 s discarded")).toBeTruthy();
	expect(screen.getByText("Retakes").nextElementSibling?.textContent).toBe("1");
	tick(2000);
	expect(screen.queryByText(/s discarded/)).toBeNull();
});

it("shows key hints, ignores repeat and accepts rapid distinct presses", async () => {
	await ready();
	fireEvent.keyDown(screen.getByLabelText("Session name"), { key: " " });
	click("Try Controls");
	for (const key of ["A", "S", "D", "Space"])
		expect(screen.getByText(key)).toBeTruthy();
	tick(1000);
	fireEvent.keyDown(window, { key: "d" });
	tick(1000);
	fireEvent.keyDown(window, { key: "d" });
	fireEvent.keyDown(window, { key: " " });
	fireEvent.keyDown(window, { key: "a", repeat: true });
	fireEvent.keyDown(window, { key: "a", metaKey: true });
	fireEvent.keyDown(window, { key: "s" });
	expect(screen.getByText("Retakes").nextElementSibling?.textContent).toBe("0");
	for (let i = 0; i < 3; i++) fireEvent.keyDown(window, { key: "a" });
	expect(screen.getByText("Retakes").nextElementSibling?.textContent).toBe("2");
	expect(button("Extended Retake").disabled).toBe(true);
	expect(screen.getByText("Paused")).toBeTruthy();
});
it("keeps capturing on blur and ignores keys until focus returns", async () => {
	await ready();
	click("Try Controls");
	fireEvent.blur(window);
	expect(screen.getByText(/Shortcuts inactive/)).toBeTruthy();
	fireEvent.keyDown(window, { key: " " });
	tick(2000);
	expect(screen.getByText("00:00:02")).toBeTruthy();
	fireEvent.focus(window);
	expect(screen.queryByText(/Shortcuts inactive/)).toBeNull();
	fireEvent.keyDown(window, { key: "s" });
	expect(screen.getByText("00:00:00")).toBeTruthy();
	expect(button("Retake").dataset.flash).toBe("true");
});
it("ignores typing even while shortcuts are enabled", async () => {
	await ready();
	click("Try Controls");
	tick(1000);
	const input = document.createElement("input");
	document.body.append(input);
	fireEvent.keyDown(input, { key: "s" });
	input.remove();
	expect(screen.getByText("00:00:01")).toBeTruthy();
});

it("loads saved shortcut hints and uses them instead of the old keys", async () => {
	vi.mocked(invoke)
		.mockResolvedValueOnce("ready")
		.mockResolvedValueOnce({
			...defaults,
			bindings: { ...defaults.bindings, pause: "P" },
		})
		.mockResolvedValueOnce([]);
	render(<App />);
	await screen.findByText("Ready");
	click("Try Controls");
	expect(button("Pause").getAttribute("aria-keyshortcuts")).toBe("P");
	fireEvent.keyDown(window, { key: " " });
	expect(screen.getByText("Recording")).toBeTruthy();
	fireEvent.keyDown(window, { key: "p" });
	expect(screen.getByText("Paused")).toBeTruthy();
});
it("never silently switches an unavailable saved input to the system microphone", async () => {
	vi.mocked(invoke)
		.mockResolvedValueOnce("ready")
		.mockResolvedValueOnce({ ...defaults, device: "missing" })
		.mockResolvedValueOnce([
			{ id: "internal", is_default: true, name: "Internal" },
		]);
	render(<App />);
	await screen.findByText("Internal · Default");
	expect(screen.getByText("Selected microphone unavailable")).toBeTruthy();
	expect(button("Start Recording").disabled).toBe(true);
	expect(button("Test Microphone").disabled).toBe(true);
});

it("offers recovery at startup without modifying interrupted sessions", async () => {
	vi.mocked(invoke).mockImplementation(async (cmd) => {
		if (cmd === "recorder_state") return "ready";
		if (cmd === "load_preferences") return defaults;
		if (cmd === "list_inputs") return [];
		if (cmd === "list_sessions")
			return [{ folder: "old", title: "Old", status: "Interrupted" }];
		return null;
	});
	render(<App />);
	await screen.findByText("Review Recovery");
	click("Review Recovery");
	await screen.findByText("Recover Session");
	expect(invoke).not.toHaveBeenCalledWith("session_command", {
		action: "recover",
		folder: "old",
	});
});
