import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Span, Timeline } from "./timeline";
import type { Reading, WavFormat } from "./useMicrophone";

type Edit = "checkpoint" | "retake" | "extended";
export type Outcome =
	| { status: "saved"; path: string; warning: string | null }
	| { status: "empty" | "cancelled" }
	| { status: "failed"; message: string }
	| { status: "conflict"; path: string };
export type ExportAction =
	"retry" | "choose" | "open" | "replace" | "keep" | "cancel";
type Snapshot = {
	wav: WavFormat;
	input_ready: boolean | null;
	remaining_seconds: number;
	capacity_limit: string;
	export: Outcome | null;
	takes: {
		confirmed: Span[];
		rejected: Span[];
		attempt_start: number;
		retakes: number;
	};
	discarded_frames: number;
	last_edit: {
		sequence: number;
		action: Edit;
		frame: number;
		discarded: number;
	} | null;
	phase: "recording" | "paused" | "stopped";
	title: string;
	path: string;
	frames: number;
	reading: Reading;
	warning: string | null;
};
// Keep native coordinates in frames until formatting durations.
export function timeline({ phase, frames, takes }: Snapshot): Timeline {
	return {
		phase,
		total: frames,
		since: takes.attempt_start,
		confirmed: takes.confirmed,
		discarded: takes.rejected,
		retakes: takes.retakes,
	};
}
type Response = [Snapshot, boolean] | null;
type Action =
	"start" | "pause" | "resume" | "stop" | "cancel_close" | "save_and_quit";

export function useRecording(ready: boolean) {
	const [snapshot, setSnapshot] = useState<Snapshot>();
	const [confirm, setConfirm] = useState(false);
	const [exporting, setExporting] = useState(false);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");
	const lock = useRef(false);
	const generation = useRef(0);
	const active = !!snapshot && snapshot.phase !== "stopped";
	const update = useCallback((response: Response) => {
		setSnapshot(response?.[0]);
		setConfirm(response?.[1] ?? false);
	}, []);

	const pausedRefresh = useRef<(() => void) | null>(null);
	const paused = snapshot?.phase === "paused";
	useEffect(() => {
		if (!ready || !paused || busy) return;
		let cancelled = false;
		let queue = Promise.resolve();
		function refresh(action: "status" | "check_input") {
			const n = generation.current;
			const stale = () => cancelled || lock.current || generation.current !== n;
			queue = queue.then(async () => {
				if (stale()) return;
				try {
					const result = await invoke<Response>("recording_command", {
						action,
					});
					if (!stale()) update(result);
				} catch (e) {
					if (!stale()) setError(String(e));
				}
			});
		}
		const status = () => refresh("status");
		const check = () => refresh("check_input");
		pausedRefresh.current = status;
		const subscriptions = [
			listen("audio-inputs-changed", check),
			listen("recording-close-requested", status),
		];
		// Reconcile changes that happened while the worker was entering pause.
		void Promise.all(subscriptions)
			.then(check)
			.catch((e) => {
				if (!cancelled) setError(String(e));
			});
		return () => {
			cancelled = true;
			pausedRefresh.current = null;
			for (const subscription of subscriptions)
				void subscription.then((unlisten) => unlisten()).catch(() => {});
		};
	}, [ready, paused, busy, update]);

	useEffect(() => {
		if (!ready || snapshot?.phase === "stopped" || snapshot?.phase === "paused")
			return;
		let cancelled = false;
		let timer: number;
		async function poll() {
			if (lock.current) {
				timer = window.setTimeout(poll, 50);
				return;
			}
			const n = generation.current;
			try {
				const result = await invoke<Response>("recording_command", {
					action: "status",
				});
				if (cancelled) return;
				if (result?.[0].phase === "stopped" || n === generation.current) {
					update(result);
					if (!result) return;
				}
			} catch (e) {
				if (cancelled) return;
				if (n === generation.current) setError(String(e));
			}
			timer = window.setTimeout(poll, 50);
		}
		void poll();
		return () => {
			cancelled = true;
			clearTimeout(timer);
		};
	}, [ready, update, snapshot?.phase]);

	// Serialize enqueue acknowledgements only. Disk writes happen on the worker.
	const pending = useRef(Promise.resolve());
	function edit(action: Edit) {
		if (lock.current) return;
		pending.current = pending.current.then(async () => {
			try {
				await invoke<number>("edit_recording", { action });
				pausedRefresh.current?.();
			} catch (e) {
				setError(String(e));
			}
		});
	}
	async function command(
		action: Action,
		input?: { id: string; title: string },
	) {
		if (lock.current) return;
		lock.current = true;
		generation.current++;
		setBusy(true);
		setExporting(action === "stop" || action === "save_and_quit");
		setError("");
		try {
			await pending.current;
			const result =
				action === "start"
					? await invoke<Response>("start_recording", input)
					: await invoke<Response>("recording_command", { action });
			if (result || action === "start") update(result);
		} catch (e) {
			setError(String(e));
		} finally {
			lock.current = false;
			setBusy(false);
			setExporting(false);
		}
	}
	async function recover(action: ExportAction) {
		if (lock.current || !snapshot) return;
		lock.current = true;
		setBusy(true);
		setError("");
		try {
			const result = await resolveExport(action);
			if (result) setSnapshot({ ...snapshot, export: result });
		} catch (e) {
			setError(String(e));
		} finally {
			lock.current = false;
			setBusy(false);
		}
	}
	return {
		recover,
		exporting,
		snapshot,
		active,
		confirm,
		busy,
		error,
		command,
		edit,
		clearSaved: () => {
			update(null);
			setError("");
		},
	};
}

export async function resolveExport(
	action: ExportAction,
): Promise<Outcome | null> {
	const result = await invoke<Outcome | null>("export_command", { action });
	return action === "cancel" ? { status: "cancelled" } : result;
}
