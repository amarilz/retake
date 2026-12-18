import {
	ChevronLeft,
	ChevronRight,
	Pause,
	Play,
	Scissors,
	Square,
} from "lucide-react";
import { useEffect, useRef } from "react";
import { blockTime, clock } from "../shared/timeline";
import { JoinWaveform } from "./JoinWaveform";
import type { Playback } from "./playback";

export function JoinReview({
	player,
	speed,
	selected,
	completed,
	playing,
	jump,
	toggle,
	stop,
}: {
	player: Playback;
	speed: number;
	selected: number;
	completed: Set<number>;
	playing: boolean;
	jump: (index: number) => void;
	toggle: () => void;
	stop: () => void;
}) {
	const { joins, rate } = player.info;
	const join = joins[selected];
	const reason = join.retake
		? join.pause
			? "Retake + Pause"
			: "Retake"
		: "Pause";
	const panel = useRef<HTMLElement>(null);
	useEffect(() => {
		panel.current?.scrollIntoView?.({ block: "nearest" });
	}, []);
	const rail = useRef<HTMLFieldSetElement>(null);
	useEffect(() => {
		const row = rail.current;
		const item = row?.children[selected] as HTMLElement | undefined;
		if (row && item)
			row.scrollLeft =
				item.offsetLeft - (row.clientWidth - item.offsetWidth) / 2;
	}, [selected]);
	return (
		<section ref={panel} aria-label="Join review" className="join-review">
			<div className="flex items-center justify-between gap-2">
				<strong aria-live="polite">
					Join {selected + 1} of {joins.length}
				</strong>
				<span>
					{completed.size} reviewed ·{" "}
					{Math.round((100 * completed.size) / joins.length)}%
				</span>
			</div>
			<fieldset ref={rail} className="join-rail" aria-label="Review progress">
				{joins.map(({ frame }, i) => {
					const label = `Join ${i + 1} · ${clock((frame * 1000) / rate, true)}${completed.has(i) ? " · Reviewed" : ""}`;
					return (
						<button
							type="button"
							key={frame}
							title={label}
							aria-label={label}
							aria-current={i === selected ? "step" : undefined}
							data-reviewed={completed.has(i)}
							onClick={() => jump(i)}
						/>
					);
				})}
			</fieldset>
			<div className="join-reason">
				{join.retake ? <Scissors size={15} /> : <Pause size={15} />}
				<strong>{reason}</strong>
				{join.removed > 0 && (
					<span>· {blockTime(join.removed, rate)} removed</span>
				)}
				<span className="ml-auto font-mono">
					{clock((join.frame * 1000) / rate, true)}
				</span>
			</div>
			<JoinWaveform
				key={selected}
				player={player}
				playing={playing}
				index={selected}
				speed={speed}
			/>
			<div className="join-actions">
				<button
					type="button"
					disabled={selected === 0}
					onClick={() => jump(selected - 1)}
				>
					<ChevronLeft size={15} />
					Previous
				</button>
				<button
					type="button"
					aria-label={playing ? "Pause audio" : "Play audio"}
					onClick={toggle}
				>
					{playing ? <Pause size={17} /> : <Play size={17} />}
				</button>
				<button
					type="button"
					disabled={selected + 1 === joins.length}
					onClick={() => jump(selected + 1)}
				>
					Next
					<ChevronRight size={15} />
				</button>
				<button type="button" onClick={stop}>
					<Square size={13} />
					Stop Review
				</button>
			</div>
		</section>
	);
}
