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
import { App } from "./App";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
HTMLCanvasElement.prototype.getContext = vi.fn(() => null);
afterEach(() => {
	cleanup();
	vi.useRealTimers();
	vi.restoreAllMocks();
});

it("waits for the desktop command before reporting readiness", async () => {
	vi.mocked(invoke).mockResolvedValueOnce("ready");
	render(<App />);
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
	vi.mocked(invoke).mockResolvedValueOnce("ready");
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
	click("Sessions");
	click("Back to Recorder");
	click("Start Recording");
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
	click("Start Recording");
	tick(2000);
	expect(screen.getByText("00:00:02")).toBeTruthy();
	click("Retake");
	expect(screen.getByText("Retake · 2.0 s discarded")).toBeTruthy();
	expect(screen.getByText("Retakes").nextElementSibling?.textContent).toBe("1");
	tick(2000);
	expect(screen.queryByText(/s discarded/)).toBeNull();
});
