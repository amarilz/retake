// Disposable UI fixture. Real frame accounting belongs to retake-core.
export type Action =
	"start" | "checkpoint" | "retake" | "extended" | "pause" | "stop";
export type Span = { start: number; end: number };
export type Preview = {
	phase: "idle" | "recording" | "paused" | "stopped";
	total: number;
	since: number;
	confirmed: Span[];
	discarded: Span[];
	retakes: number;
};
export function initial(): Preview {
	return {
		phase: "idle",
		total: 0,
		since: 0,
		confirmed: [],
		discarded: [],
		retakes: 0,
	};
}

export function running(s: Preview) {
	return s.phase === "recording" || s.phase === "paused";
}
export function enabled(s: Preview, action: Action) {
	if (action === "start") return !running(s);
	if (!running(s)) return false;
	if (action === "extended") return s.confirmed.length > 0;
	if (action === "checkpoint" || action === "retake") return s.total > s.since;
	return true;
}

export function advance(s: Preview, ms: number): Preview {
	return s.phase === "recording" && ms > 0 ? { ...s, total: s.total + ms } : s;
}

export function apply(s: Preview, action: Action): Preview {
	if (!enabled(s, action)) return s;
	const block = { start: s.since, end: s.total };
	switch (action) {
		case "start":
			return { ...initial(), phase: "recording" };
		case "pause":
			return { ...s, phase: s.phase === "paused" ? "recording" : "paused" };
		case "stop":
		case "checkpoint":
			return {
				...s,
				phase: action === "stop" ? "stopped" : s.phase,
				since: s.total,
				confirmed: s.total > s.since ? [...s.confirmed, block] : s.confirmed,
			};
		case "extended":
		case "retake": {
			const confirmed = [...s.confirmed];
			const start =
				action === "extended" ? (confirmed.pop()?.start ?? s.since) : s.since;
			const discarded = s.discarded.filter((range) => range.end <= start);
			const previous = discarded.at(-1);
			if (previous?.end === start) discarded.pop();
			discarded.push({
				start: previous?.end === start ? previous.start : start,
				end: s.total,
			});
			return {
				...s,
				confirmed,
				discarded,
				retakes: s.retakes + 1,
				since: s.total,
			};
		}
	}
}
export function discardedTime(s: Preview) {
	return s.discarded.reduce((sum, r) => sum + r.end - r.start, 0);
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
