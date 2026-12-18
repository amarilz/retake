import { invoke } from "@tauri-apps/api/core";
import { memo, useEffect, useMemo, useState } from "react";
import type { Playback } from "./playback";

type Waves = { before: number[]; cut: number[]; after: number[] };

const Wave = memo(function Wave({
	name,
	peaks,
	gain,
}: {
	name: "Before" | "Skipped" | "After";
	peaks?: number[];
	gain: number;
}) {
	const path = peaks
		?.map((value, i) => {
			const h = Math.max(0.7, value * gain * 29);
			return `M${i + 0.5} ${32 - h}v${2 * h}`;
		})
		.join("");
	return (
		<div className="join-wave" data-cut={name === "Skipped"}>
			<span>{name}</span>
			{peaks?.length ? (
				<svg
					aria-hidden="true"
					viewBox={`0 0 ${peaks.length} 64`}
					preserveAspectRatio="none"
				>
					<path stroke="currentColor" strokeWidth="0.76" d={path} />
				</svg>
			) : null}
		</div>
	);
});

export function JoinWaveform({
	player,
	index,
	playing,
	speed,
}: {
	player: Playback;
	index: number;
	playing: boolean;
	speed: number;
}) {
	const { joins, rate } = player.info;
	const join = joins[index];
	const [waves, setWaves] = useState<Waves | null>();
	const [position, setPosition] = useState(() => player.position);
	useEffect(() => {
		let current = true;
		invoke<Waves>("review_waveforms", { id: player.id, index }).then(
			(data) => {
				if (current) setWaves(data);
			},
			() => {
				if (current) setWaves(null);
			},
		);
		return () => {
			current = false;
		};
	}, [player, index]);
	useEffect(() => {
		if (!playing) {
			setPosition(player.position);
			return;
		}
		let animation: number;
		function tick() {
			setPosition(player.position);
			animation = requestAnimationFrame(tick);
		}
		tick();
		return () => cancelAnimationFrame(animation);
	}, [player, playing]);

	// Each side represents its actual clipped Clean interval. The middle
	// column is a compressed RAW reference and never consumes playback time.
	const side = join.retake ? 38 : 50;
	const before = position < join.frame;
	const x = before
		? (side * Math.max(0, position - join.start)) / (join.frame - join.start)
		: 100 -
			side +
			side * Math.min(1, (position - join.frame) / (join.end - join.frame));
	const remaining = (join.frame - position) / (rate * speed);
	const crossing = !before && remaining > -0.35;
	const caption = before
		? `Join in ${(Math.ceil(remaining * 10) / 10).toFixed(1)} s`
		: crossing
			? "JOIN"
			: "After join";
	const gain = useMemo(
		() =>
			waves
				? 1 / Math.max(0.05, ...waves.before, ...waves.cut, ...waves.after)
				: 1,
		[waves],
	);
	return (
		<div className="join-visual" data-crossing={crossing}>
			<div
				className="join-plot"
				style={{
					gridTemplateColumns: join.retake
						? `${side}% ${100 - 2 * side}% ${side}%`
						: "50% 50%",
				}}
			>
				<Wave name="Before" peaks={waves?.before} gain={gain} />
				{join.retake && <Wave name="Skipped" peaks={waves?.cut} gain={gain} />}
				<Wave name="After" peaks={waves?.after} gain={gain} />
				<div className="join-seam" style={{ left: `${100 - side}%` }} />
				<div
					className="join-playhead"
					aria-hidden="true"
					style={{ left: `${x}%` }}
				/>
			</div>
			<div className="join-clock">
				<span>−{((join.frame - join.start) / rate).toFixed(1)} s</span>
				<strong>{caption}</strong>
				<span>+{((join.end - join.frame) / rate).toFixed(1)} s</span>
			</div>
			{waves === null && (
				<p role="status">
					Waveform unavailable. Clean audio is still playable.
				</p>
			)}
		</div>
	);
}
