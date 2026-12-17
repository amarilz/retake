import { useCallback, useEffect, useRef, useState } from "react";
import { type Action, advance, apply, discardedTime, initial } from "./preview";

export function usePreview() {
	const [session, setSession] = useState(initial);
	const current = useRef(session);
	const last = useRef(0);
	const [feedback, setFeedback] = useState<{ action: Action; text: string }>();
	const sync = useCallback((action?: Action) => {
		const now = Math.floor(performance.now());
		const before = advance(current.current, now - last.current);
		last.current = now;
		const next = action ? apply(before, action) : before;
		current.current = next;
		setSession(next);
		if (!action || before === next) return;
		const lost = (discardedTime(next) - discardedTime(before)) / 1000;
		const text = {
			start: "Preview started",
			stop: "Preview stopped · No audio saved",
			pause: next.phase === "paused" ? "Preview paused" : "Preview resumed",
			checkpoint: "Checkpoint created",
			retake: "Retake",
			extended: "Extended retake",
		}[action];
		setFeedback({
			action,
			text: lost ? `${text} · ${lost.toFixed(1)} s discarded` : text,
		});
	}, []);
	useEffect(() => {
		if (session.phase !== "recording") return;
		const id = setInterval(() => sync(), 40);
		return () => clearInterval(id);
	}, [session.phase, sync]);
	useEffect(() => {
		if (!feedback) return;
		const id = setTimeout(() => setFeedback(undefined), 2000);
		return () => clearTimeout(id);
	}, [feedback]);
	return { session, feedback, dispatch: sync };
}
