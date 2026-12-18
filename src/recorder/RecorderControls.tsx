import {
	Bookmark,
	Clock3,
	Pause,
	Play,
	RotateCcw,
	SkipBack,
	Square,
	Timer,
	Trash2,
} from "lucide-react";
import { useContext } from "react";
import { ShortcutContext } from "../shared/shortcuts";
import {
	type Action,
	blockTime,
	clock,
	enabled,
	type Timeline,
} from "../shared/timeline";

export function Controls({
	session: s,
	rate,
	focused,
	dispatch,
	flash,
	busy = false,
	waiting = false,
	sequence = 0,
}: {
	session: Timeline;
	rate: number;
	focused: boolean;
	dispatch: (action: Action) => void;
	flash?: Action;
	busy?: boolean;
	waiting?: boolean;
	sequence?: number;
}) {
	const keys: Partial<Record<Action, string>> = useContext(ShortcutContext);
	const paused = s.phase === "paused";
	const current = s.total - s.since;
	const previous = s.confirmed.at(-1);
	// RAW positions can include earlier discarded attempts between these blocks.
	const details: Partial<Record<Action, string>> = {
		extended: previous
			? `−${blockTime(current + (previous.end - previous.start), rate)}`
			: "—",
		retake: current ? `−${blockTime(current, rate)}` : "—",
		checkpoint: `Block #${s.confirmed.length + 1}`,
	};
	const descriptions: Partial<Record<Action, string>> = {
		extended: previous
			? "Discard the current block and the last confirmed block"
			: "No confirmed block yet",
		retake: "Discard the current block",
		checkpoint: "Keep the current block and start a new one",
	};
	const controls = [
		["extended", "Previous", SkipBack],
		["retake", "Retake", RotateCcw],
		["checkpoint", "Checkpoint", Bookmark],
		["pause", paused ? "Resume" : "Pause", paused ? Play : Pause],
		["stop", "Stop", Square],
	] as const;
	return (
		<div className="controls" data-focused={focused}>
			{controls.map(([action, label, Icon]) => (
				<button
					key={action === flash ? action + sequence : action}
					aria-label={label}
					title={descriptions[action]}
					aria-description={
						details[action] && `${descriptions[action]} · ${details[action]}`
					}
					aria-keyshortcuts={keys[action]}
					data-action={action}
					data-flash={action === flash}
					type="button"
					disabled={
						busy || (waiting && action === "pause") || !enabled(s, action)
					}
					onClick={() => dispatch(action)}
				>
					<span className="control-label">
						<Icon size={17} />
						{label}
						{keys[action] && <kbd>{keys[action]}</kbd>}
					</span>
					{details[action] && <small>{details[action]}</small>}
				</button>
			))}
		</div>
	);
}
export function Statistics({
	session: s,
	rate,
	lost,
}: {
	session: Timeline;
	rate: number;
	lost: number;
}) {
	const duration = (frames: number) => clock((frames * 1000) / rate);
	const stats = [
		["Total Duration", duration(s.total), Clock3],
		["Discarded Audio", duration(lost), Trash2],
		["Retakes", s.retakes, RotateCcw],
		["Current Block", duration(s.total - s.since), Timer],
	] as const;
	return (
		<dl>
			{stats.map(([label, value, Icon]) => (
				<div key={label}>
					<dt>
						<Icon size={14} />
						{label}
					</dt>
					<dd>{value}</dd>
				</div>
			))}
		</dl>
	);
}
