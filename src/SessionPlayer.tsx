import { invoke } from "@tauri-apps/api/core";
import { Pause, Play, Volume2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Playback, type TrackInfo } from "./playback";
import { clock } from "./preview";

export function SessionPlayer({
	folder,
	hasClean,
}: {
	folder: string;
	hasClean: boolean;
}) {
	const [clean, setClean] = useState(hasClean);
	const [volume, setVolume] = useState(0.8);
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
				<label className="ml-auto flex gap-2 items-center">
					<Volume2 size={16} />
					<input
						type="range"
						min="0"
						max="1"
						step="0.01"
						value={volume}
						aria-label="Volume"
						onChange={(e) => setVolume(e.target.valueAsNumber)}
					/>
				</label>
			</div>
			<Transport
				key={clean ? "clean" : "raw"}
				folder={folder}
				clean={clean}
				volume={volume}
			/>
		</section>
	);
}

function Transport({
	folder,
	clean,
	volume,
}: {
	folder: string;
	clean: boolean;
	volume: number;
}) {
	const [player, setPlayer] = useState<Playback>();
	const [error, setError] = useState("");
	const [playing, setPlaying] = useState(false);
	const [position, setPosition] = useState(0);
	useEffect(() => {
		let current = true;
		let track: Playback | undefined;
		invoke<[number, TrackInfo]>("open_track", { folder, clean })
			.then(([id, info]) => {
				track = new Playback(id, info, (message) => {
					setPlaying(false);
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
		if (player) player.volume = volume;
	}, [player, volume]);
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
	const { frames, rate } = player.info;
	const display = (frame: number) => clock((frame * 1000) / rate, true);
	function play(start: number) {
		if (!player) return;
		setError("");
		setPlaying(true);
		setPosition(start);
		void player.play(start, frames, () => {
			setPosition(frames);
			setPlaying(false);
		});
	}
	function seek(frame: number) {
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
						} else play(position === frames ? 0 : position);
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
			{error && <p role="alert">{error}</p>}
		</>
	);
}
