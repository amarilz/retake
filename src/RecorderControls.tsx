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
import {
	type Action,
	clock,
	discardedTime,
	enabled,
	type Preview,
} from "./preview";
import { ShortcutContext } from "./shortcuts";

export function Controls({
	session: s,
	focused,
	dispatch,
	flash,
	busy = false,
	waiting = false,
	sequence = 0,
}: {
	session: Preview;
	focused: boolean;
	dispatch: (action: Action) => void;
	flash?: Action;
	busy?: boolean;
	waiting?: boolean;
	sequence?: number;
}) {
	const keys: Partial<Record<Action, string>> = useContext(ShortcutContext);
	const paused = s.phase === "paused";
	const controls = [
		["extended", "Extended Retake", SkipBack],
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
					aria-keyshortcuts={keys[action]}
					data-action={action}
					data-flash={action === flash}
					type="button"
					disabled={
						busy || (waiting && action === "pause") || !enabled(s, action)
					}
					onClick={() => dispatch(action)}
				>
					<Icon size={17} />
					{label}
					{keys[action] && <kbd>{keys[action]}</kbd>}
				</button>
			))}
		</div>
	);
}
export function Statistics({
	session: s,
	rate = 1000,
	lost = discardedTime(s),
}: {
	session: Preview;
	rate?: number;
	lost?: number;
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
