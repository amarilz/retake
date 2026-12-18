import { invoke } from "@tauri-apps/api/core";
import { Gauge, Pause, Play } from "lucide-react";
import { useEffect, useState } from "react";
import { Playback, type TrackInfo } from "./playback";
import { clock } from "./timeline";

export function SessionPlayer({
	folder,
	hasClean,
}: {
	folder: string;
	hasClean: boolean;
}) {
	const [speed, setSpeed] = useState(1);
	const [clean, setClean] = useState(hasClean);
	return (
		<section aria-label="Session player" className="player">
			<div className="flex gap-2 items-center">
				<button
					type="button"
					aria-pressed={!clean}
					onClick={() => setClean(false)}
				>
					RAW
				</button>
				<button
					type="button"
					aria-pressed={clean}
					disabled={!hasClean}
					onClick={() => setClean(true)}
				>
					Clean
				</button>
				<label
					className="ml-auto flex gap-2 items-center"
					title="Playback speed"
				>
					<Gauge size={16} className="shrink-0" aria-hidden="true" />
					<input
						type="range"
						min="0.1"
						max="2"
						step="0.1"
						aria-label="Playback speed"
						aria-valuetext={`${speed}×`}
						value={speed}
						onChange={(e) => setSpeed(e.target.valueAsNumber)}
					/>
					<span className="w-10 shrink-0 text-right font-mono text-sm">
						{speed}×
					</span>
				</label>
			</div>
			<Transport
				speed={speed}
				key={clean ? "clean" : "raw"}
				folder={folder}
				clean={clean}
			/>
		</section>
	);
}

function Transport({
	folder,
	clean,
	speed,
}: {
	folder: string;
	clean: boolean;
	speed: number;
}) {
	const [player, setPlayer] = useState<Playback>();
	const [error, setError] = useState("");
	const [playing, setPlaying] = useState(false);
	const [selected, setSelected] = useState(0);
	const [review, setReview] = useState<"single" | "all" | null>(null);
	const [position, setPosition] = useState(0);
	useEffect(() => {
		let current = true;
		let track: Playback | undefined;
		invoke<[number, TrackInfo]>("open_track", { folder, clean })
			.then(([id, info]) => {
				track = new Playback(id, info, (message) => {
					setPlaying(false);
					setReview(null);
					setError(message);
				});
				if (current) setPlayer(track);
				else track.dispose();
			})
			.catch((e) => {
				if (current) setError(String(e));
			});
		return () => {
			current = false;
			track?.dispose();
		};
	}, [folder, clean]);
	useEffect(() => {
		player?.setSpeed(speed);
	}, [player, speed]);
	useEffect(() => {
		if (!player || !playing) return;
		const timer = setInterval(() => setPosition(player.position), 60);
		return () => clearInterval(timer);
	}, [player, playing]);
	if (!player)
		return error ? (
			<p role="alert">{error}</p>
		) : (
			<p role="status">Loading audio…</p>
		);
	const { frames, rate, joins } = player.info;
	const display = (frame: number) => clock((frame * 1000) / rate, true);
	const join = joins[selected];
	function play(start: number, index = selected, mode: typeof review = null) {
		if (!player) return;
		const end = mode ? joins[index].end : frames;
		setReview(mode);
		setSelected(index);
		setError("");
		setPlaying(true);
		setPosition(start);
		void player.play(start, end, () => {
			if (mode === "all" && index + 1 < joins.length) {
				play(joins[index + 1].start, index + 1, "all");
				return;
			}
			setPosition(end);
			setPlaying(false);
			setReview(null);
		});
	}
	function preview(index: number, all = false) {
		play(joins[index].start, index, all ? "all" : "single");
	}
	function seek(frame: number) {
		setReview(null);
		setPosition(frame);
		if (playing && frame < frames) play(frame);
		else if (playing) {
			player?.pause();
			setPlaying(false);
		}
	}
	return (
		<>
			<div className="transport">
				<button
					type="button"
					aria-label={playing ? "Pause audio" : "Play audio"}
					onClick={() => {
						if (playing) {
							setPosition(player.pause());
							setPlaying(false);
						} else if (review)
							play(
								position >= join.end ? join.start : position,
								selected,
								review,
							);
						else play(position === frames ? 0 : position);
					}}
				>
					{playing ? <Pause size={16} /> : <Play size={16} />}
				</button>
				<span>{display(position)}</span>
				<input
					type="range"
					min={0}
					max={frames}
					step={1}
					value={position}
					aria-label="Seek"
					aria-valuetext={display(position)}
					onChange={(e) => seek(e.target.valueAsNumber)}
				/>
				<span>{display(frames)}</span>
			</div>
			{clean &&
				(join ? (
					<section aria-label="Join review" className="join-review">
						<div
							aria-live="polite"
							className="flex items-center flex-wrap gap-3"
						>
							<strong>
								Join {selected + 1} of {joins.length}
							</strong>
							{join.retake && <span className="retake-join">Retake</span>}
							{join.pause && <span className="pause-join">Pause</span>}
							<span className="font-mono">{display(join.frame)}</span>
						</div>
						<div className="flex gap-2 flex-wrap">
							<button
								type="button"
								disabled={selected === 0}
								onClick={() => preview(selected - 1)}
							>
								Previous
							</button>
							<button type="button" onClick={() => preview(selected)}>
								Play Join
							</button>
							<button
								type="button"
								disabled={selected + 1 >= joins.length}
								onClick={() => preview(selected + 1)}
							>
								Next
							</button>
							{review && (
								<button
									type="button"
									onClick={() => {
										if (playing) setPosition(player.pause());
										setPlaying(false);
										setReview(null);
									}}
								>
									Stop Review
								</button>
							)}
							{review !== "all" && (
								<button type="button" onClick={() => preview(0, true)}>
									Review All
								</button>
							)}
						</div>
					</section>
				) : (
					<p>No joins to review</p>
				))}
			{error && <p role="alert">{error}</p>}
		</>
	);
}
