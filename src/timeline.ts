export type Action = "checkpoint" | "retake" | "extended" | "pause" | "stop";
export type Span = { start: number; end: number };
export type Timeline = {
	phase: "idle" | "recording" | "paused" | "stopped";
	total: number;
	since: number;
	confirmed: Span[];
	discarded: Span[];
	retakes: number;
};
export function emptyTimeline(): Timeline {
	return {
		phase: "idle",
		total: 0,
		since: 0,
		confirmed: [],
		discarded: [],
		retakes: 0,
	};
}

function running(s: Timeline) {
	return s.phase === "recording" || s.phase === "paused";
}
export function enabled(s: Timeline, action: Action) {
	if (!running(s)) return false;
	if (action === "extended") return s.confirmed.length > 0;
	if (action === "checkpoint" || action === "retake") return s.total > s.since;
	return true;
}

export function clock(ms: number, full = false) {
	const seconds = Math.floor(ms / 1000);
	const parts = [
		Math.floor(seconds / 3600),
		Math.floor(seconds / 60) % 60,
		seconds % 60,
	];
	return parts
		.slice(full || parts[0] ? 0 : 1)
		.map((n) => String(n).padStart(2, "0"))
		.join(":");
}

export function blockTime(frames: number, rate: number) {
	const seconds = frames / rate;
	if (frames > 0 && seconds < 0.1) return "<0.1 s";
	return seconds < 60 ? `${seconds.toFixed(1)} s` : clock(seconds * 1000);
}
