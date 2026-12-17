import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Reading } from "./useMicrophone";

type Snapshot = {
	phase: "recording" | "paused" | "stopped";
	title: string;
	path: string;
	frames: number;
	reading: Reading;
	warning: string | null;
};
type Response = [Snapshot, boolean] | null;
type Action =
	"start" | "pause" | "resume" | "stop" | "cancel_close" | "save_and_quit";

export function useRecording(ready: boolean) {
	const [snapshot, setSnapshot] = useState<Snapshot>();
	const [confirm, setConfirm] = useState(false);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");
	const lock = useRef(false);
	const generation = useRef(0);
	const active = !!snapshot && snapshot.phase !== "stopped";
	const update = useCallback((response: Response) => {
		setSnapshot(response?.[0]);
		setConfirm(response?.[1] ?? false);
	}, []);

	useEffect(() => {
		if (!ready || snapshot?.phase === "stopped") return;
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
				if (n === generation.current) {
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

	async function command(
		action: Action,
		input?: { id: string; title: string },
	) {
		if (lock.current) return;
		lock.current = true;
		generation.current++;
		setBusy(true);
		setError("");
		try {
			const result =
				action === "start"
					? await invoke<Response>("start_recording", input)
					: await invoke<Response>("recording_command", { action });
			update(result);
		} catch (e) {
			setError(String(e));
		} finally {
			lock.current = false;
			setBusy(false);
		}
	}
	return {
		snapshot,
		active,
		confirm,
		busy,
		error,
		command,
		clearSaved: () => {
			update(null);
			setError("");
		},
	};
}
