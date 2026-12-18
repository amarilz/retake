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
	wav: { rate: 44100, channels: 2, bits: 24, fallback: true },
	id: "session-1",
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
// Dialog buttons become accessible only after the effect that calls
// showModal, which can run after the dialog text is already rendered.
async function press(name: string) {
	fireEvent.click(await screen.findByRole("button", { name }));
}
beforeEach(() => {
	HTMLDialogElement.prototype.showModal = function () {
		this.open = true;
	};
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
	expect(screen.getByText("44.1 kHz · Stereo · 24-bit PCM")).toBeTruthy();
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

it.each([
	["Cancel", "cancel"],
	["Keep Both", "keep"],
	["Replace", "replace"],
])("resolves a manual conflict with %s", async (label, action) => {
	HTMLDialogElement.prototype.showModal = function () {
		this.open = true;
	};
	call
		.mockResolvedValueOnce([row])
		.mockResolvedValueOnce({ status: "conflict", path: "Copy.wav" })
		.mockResolvedValueOnce(
			action === "cancel" ? null : { status: "saved", path: "Selected.wav" },
		);
	render(<Sessions back={() => {}} />);
	await screen.findByText("Episode");
	click("Export Clean");
	await screen.findByText("File already exists");
	expect(call).toHaveBeenCalledWith("session_command", {
		folder: "copied",
		action: "export",
	});
	await press(label);
	await screen.findByText(
		action === "cancel"
			? "Clean export cancelled"
			: /Saved Clean · Selected.wav/,
	);
	expect(call).toHaveBeenLastCalledWith("export_command", { action });
});
it("disables empty exports and accepts cancellation in the native picker", async () => {
	call
		.mockResolvedValueOnce([
			row,
			{
				...row,
				folder: "none",
				title: "Empty",
				status: "No clean audio",
				can_export: false,
			},
		])
		.mockResolvedValueOnce(null);
	render(<Sessions back={() => {}} />);
	await screen.findByText("Episode");
	expect(
		within(screen.getByRole("article", { name: "Empty" }))
			.getByText("Export Clean")
			.hasAttribute("disabled"),
	).toBe(true);
	fireEvent.click(
		within(screen.getByRole("article", { name: "Episode" })).getByText(
			"Export Clean",
		),
	);
	await screen.findByText("Clean export cancelled");
	expect(call).toHaveBeenCalledTimes(2);
});

it("offers recovery once and refreshes the finalized session", async () => {
	call
		.mockResolvedValueOnce([
			{ ...row, status: "Interrupted", can_export: false },
		])
		.mockResolvedValueOnce({ status: "saved", path: "Restored-clean.wav" })
		.mockResolvedValueOnce([{ ...row, recovered: true }]);
	render(<Sessions back={() => {}} />);
	await screen.findByText("Recover Session");
	expect(screen.queryByText("Player")).toBeNull();
	click("Recover Session");
	await screen.findByText(/Recovered · Ready/);
	expect(call).toHaveBeenCalledWith("session_command", {
		action: "recover",
		folder: "copied",
	});
	expect(screen.queryByText("Recover Session")).toBeNull();
	expect(screen.getByText(/Restored-clean.wav/)).toBeTruthy();
});

it("requires confirmation and removes only the chosen folder even with duplicate titles", async () => {
	const deleted = vi.fn();
	call
		.mockResolvedValueOnce([row, { ...row, folder: "other" }])
		.mockResolvedValueOnce(undefined);
	render(<Sessions back={() => {}} onDeleted={deleted} />);
	const first = (await screen.findAllByRole("article"))[0];
	const request = () =>
		fireEvent.click(within(first).getByRole("button", { name: "Delete" }));
	request();
	expect(screen.getByRole("dialog").textContent).toContain("copied");
	click("Cancel");
	expect(call).toHaveBeenCalledTimes(1);
	request();
	fireEvent(
		screen.getByRole("dialog"),
		new Event("cancel", { cancelable: true }),
	);
	expect(screen.queryByRole("dialog")).toBeNull();
	expect(call).toHaveBeenCalledTimes(1);
	request();
	click("Move to Trash");
	await screen.findByRole("article");
	expect(first.isConnected).toBe(false);
	expect(call).toHaveBeenCalledWith("delete_session", {
		folder: row.folder,
		id: row.id,
	});
	expect(deleted).toHaveBeenCalledWith(row.folder);
});

it("keeps the session visible if Trash fails and supports retry", async () => {
	call
		.mockResolvedValueOnce([row])
		.mockRejectedValueOnce("Session is in use")
		.mockResolvedValueOnce(undefined);
	render(<Sessions back={() => {}} />);
	await screen.findByText("Delete");
	click("Delete");
	click("Move to Trash");
	await screen.findByText("Session is in use");
	click("Delete");
	click("Move to Trash");
	await screen.findByText("No sessions yet");
});
