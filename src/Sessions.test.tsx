// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Sessions } from "./Sessions";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const call = vi.mocked(invoke);
const row = {
	folder: "copied",
	title: "Episode",
	created_at: "2026-12-17T17:00:00Z",
	raw_ms: 65000,
	clean_ms: 40000,
	retakes: 2,
	status: "Ready",
	can_export: true,
};
function click(name: string) {
	fireEvent.click(screen.getByRole("button", { name }));
}
beforeEach(() => {
	call.mockReset();
});
afterEach(cleanup);

it("refreshes the root and isolates a broken folder", async () => {
	call
		.mockResolvedValueOnce([])
		.mockResolvedValueOnce([
			row,
			{ folder: "old", title: "Old", issue: "Bad WAV", status: "Damaged" },
		]);
	render(<Sessions back={() => {}} />);
	await screen.findByText("No sessions yet");
	click("Refresh");
	await screen.findByText("00:01:05");
	expect(screen.getByText("00:00:40")).toBeTruthy();
	expect(screen.getByText("2")).toBeTruthy();
	expect(screen.getByText("Bad WAV")).toBeTruthy();
	const damaged = within(screen.getByRole("article", { name: "Old" }));
	expect(damaged.queryByText("Rename")).toBeNull();
	fireEvent.click(damaged.getByText("Open Folder"));
	expect(call).toHaveBeenCalledWith("session_command", {
		action: "open",
		folder: "old",
	});
	await screen.findByText("Ready");
});
it("renames by folder and keeps the previous title on failure", async () => {
	call
		.mockResolvedValueOnce([row])
		.mockRejectedValueOnce("Read only")
		.mockResolvedValueOnce(null);
	render(<Sessions back={() => {}} />);
	await screen.findByText("Episode");
	click("Rename");
	const input = screen.getByLabelText("Session title");
	fireEvent.change(input, { target: { value: "  " } });
	expect(screen.getByText("Save").hasAttribute("disabled")).toBe(true);
	fireEvent.change(input, { target: { value: " New title " } });
	click("Save");
	await screen.findByText("Read only");
	expect(screen.getByText("Episode")).toBeTruthy();
	click("Save");
	await screen.findByText("New title");
	expect(call).toHaveBeenLastCalledWith("session_command", {
		folder: "copied",
		action: "rename",
		title: "New title",
	});
});
