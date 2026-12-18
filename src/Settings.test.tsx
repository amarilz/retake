// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { App } from "./App";
import { defaults } from "./preferences";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const devices = [
	{
		id: "internal",
		name: "Internal",
		is_default: true,
		formats: [{ rate: 48000, channels: 1 }],
	},
	{ id: "jack", name: "Lavalier", formats: [{ rate: 44100, channels: 2 }] },
];
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}
function change(name: string, value: string) {
	fireEvent.change(screen.getByLabelText(name), { target: { value } });
}
function bind(name: string, key: string) {
	fireEvent.keyDown(screen.getByLabelText(name), { key });
}
beforeEach(async () => {
	vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
	call.mockReset().mockImplementation(async (cmd, args) => {
		if (cmd === "recorder_state") return "ready";
		if (cmd === "load_preferences") return defaults;
		if (cmd === "list_inputs") return devices;
		if (cmd === "choose_recording_folder") return "/Volumes/Audio";
		if (cmd === "save_preferences")
			return (args as { preferences: typeof defaults }).preferences;
		if (cmd === "list_sessions") return [];
		return null;
	});
	render(<App />);
	await screen.findByText("Lavalier");
	click("Settings");
});
afterEach(() => {
	cleanup();
	vi.restoreAllMocks();
});
it("saves supported formats and folder and applies the new bindings", async () => {
	change("Microphone", "jack");
	change("Preferred format", "0");
	click("Choose Folder");
	await screen.findByText("/Volumes/Audio");
	expect(screen.queryByLabelText("Join fade (ms)")).toBeNull();
	expect(screen.queryByText("Session review")).toBeNull();
	expect(screen.queryByLabelText("Preview radius (seconds)")).toBeNull();
	bind("Checkpoint", "k");
	click("Save Settings");
	await screen.findByText("Settings saved");
	expect(call).toHaveBeenCalledWith("save_preferences", {
		preferences: {
			...defaults,
			device: "jack",
			rate: 44100,
			channels: 2,
			folder: "/Volumes/Audio",
			bindings: { ...defaults.bindings, checkpoint: "K" },
		},
	});
	click("Sessions");
	await screen.findByText("No sessions yet");
	click("Recorder");
	expect((screen.getByLabelText("Microphone") as HTMLSelectElement).value).toBe(
		"jack",
	);
	click("Settings");
	expect(screen.getByDisplayValue("K")).toBeTruthy();
});
it("rejects duplicate keys and restores the default map", async () => {
	bind("Checkpoint", "s");
	expect(screen.getByText("Each shortcut must be unique.")).toBeTruthy();
	expect(screen.getByText("Save Settings").hasAttribute("disabled")).toBe(true);
	bind("Checkpoint", "F2");
	expect(screen.getByText(/without modifiers/)).toBeTruthy();
	click("Restore Defaults");
	await screen.findByText("Defaults restored");
	expect(call).toHaveBeenLastCalledWith("save_preferences", {
		preferences: defaults,
	});
	expect((screen.getByLabelText("Checkpoint") as HTMLInputElement).value).toBe(
		"D",
	);
});
it("retains the previous configuration after a failed save", async () => {
	bind("Pause / Resume", "p");
	call.mockRejectedValueOnce("Read only");
	click("Save Settings");
	await screen.findByText("Read only");
	click("Recorder");
	click("Settings");
	expect(screen.getByDisplayValue("Space")).toBeTruthy();
});
