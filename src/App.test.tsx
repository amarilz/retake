// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { App } from "./App";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(cleanup);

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
