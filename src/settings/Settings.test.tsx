// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { App } from "../App";
import { defaults } from "../shared/preferences";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const devices = [
	{
		id: "internal",
		name: "Internal",
		is_default: true,
		wav: { rate: 48000, channels: 1, bits: 24, fallback: false },
	},
	{
		id: "jack",
		name: "Lavalier",
		wav: { rate: 44100, channels: 2, bits: 24, fallback: true },
	},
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
it("keeps microphone selection in Recorder when saving settings", async () => {
	expect(screen.queryByLabelText("Microphone")).toBeNull();
	expect(screen.queryByText("Refresh inputs")).toBeNull();
	click("Recorder");
	change("Microphone", "jack");
	expect(screen.queryByLabelText("Preferred format")).toBeNull();
	expect(
		screen.getByText("Fallback · 44.1 kHz · Stereo · 24-bit PCM"),
	).toBeTruthy();
	expect(call).toHaveBeenCalledWith("save_preferences", {
		preferences: { ...defaults, device: "jack" },
	});
	await screen.findByText("Settings", { selector: "button:not(:disabled)" });
	click("Settings");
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
			folder: "/Volumes/Audio",
			bindings: { ...defaults.bindings, checkpoint: "K" },
		},
	});
	click("Sessions");
	await screen.findByText("No sessions yet");
	click("Recorder");
	expect(
		screen.getByText("Fallback · 44.1 kHz · Stereo · 24-bit PCM"),
	).toBeTruthy();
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
