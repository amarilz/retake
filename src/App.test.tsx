// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import version from "../VERSION?raw";
import { App } from "./App";
import { defaults } from "./shared/preferences";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
HTMLCanvasElement.prototype.getContext = vi.fn(() => null);
afterEach(() => {
	cleanup();
	// restoreAllMocks keeps queued once values, which would leak into the next test.
	vi.mocked(invoke).mockReset();
	vi.restoreAllMocks();
});
// Answer by command rather than call order, because the app issues
// background commands whose order depends on rendering.
function backend(answers: Record<string, unknown> = {}) {
	vi.mocked(invoke).mockImplementation(async (cmd) => {
		if (cmd in answers) return answers[cmd];
		if (cmd === "recorder_state") return "ready";
		if (cmd === "load_preferences") return defaults;
		if (cmd === "list_inputs" || cmd === "list_sessions") return [];
		return null;
	});
}

it("waits for the desktop command before reporting readiness", async () => {
	backend();
	render(<App />);
	const brand = screen.getByText("Retake", { selector: "header strong span" });
	expect(brand.querySelector("small")?.textContent).toBe(`V${version.trim()}`);
	expect(screen.getByRole("status").textContent).toBe("Connecting…");
	expect(invoke).toHaveBeenCalledWith("recorder_state");
	await screen.findByText("Ready");
});

it("reports a missing desktop connection", async () => {
	vi.mocked(invoke).mockRejectedValue(new Error("Unavailable"));
	render(<App />);
	await screen.findByText("Recorder unavailable");
});

async function ready() {
	backend();
	render(<App />);
	await screen.findByText("Ready");
}
function button(name: string) {
	return screen.getByRole("button", { name }) as HTMLButtonElement;
}
function click(label: string) {
	fireEvent.click(button(label));
}
it("retains the title across navigation and requires a microphone to record", async () => {
	await ready();
	fireEvent.change(screen.getByLabelText("Session name"), {
		target: { value: "Episode 1" },
	});
	vi.mocked(invoke).mockResolvedValue([]);
	click("Sessions");
	click("Back to Recorder");
	expect(
		(screen.getByLabelText("Session name") as HTMLInputElement).value,
	).toBe("Episode 1");
	expect(button("Start Recording").disabled).toBe(true);
	expect(document.querySelectorAll("footer button")).toHaveLength(1);
	expect(screen.queryByRole("button", { name: "Checkpoint" })).toBeNull();
});
it("never silently switches an unavailable saved input to the system microphone", async () => {
	backend({
		load_preferences: { ...defaults, device: "missing" },
		list_inputs: [{ id: "internal", is_default: true, name: "Internal" }],
	});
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
