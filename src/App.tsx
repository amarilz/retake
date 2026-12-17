import { invoke } from "@tauri-apps/api/core";
import {
	AudioLines,
	Bookmark,
	Clock3,
	Folder,
	Pause,
	Play,
	RotateCcw,
	Settings2,
	SkipBack,
	Square,
	Timer,
	Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Microphone } from "./Microphone";
import { clock, discardedTime, enabled, initial, running } from "./preview";
import { RecordingPanel } from "./RecordingPanel";
import { Signal } from "./Signal";
import { keys, useShortcuts } from "./shortcuts";
import { useMicrophone } from "./useMicrophone";
import { usePreview } from "./usePreview";
import { useRecording } from "./useRecording";

const pages = [
	["Recorder", AudioLines],
	["Sessions", Folder],
	["Settings", Settings2],
] as const;

export function App() {
	const [connection, setConnection] = useState("Connecting…");
	const [page, setPage] = useState<string>("Recorder");
	const [name, setName] = useState("");
	const { session: preview, dispatch, feedback } = usePreview();
	const active = running(preview);
	const mic = useMicrophone(connection === "Ready");
	const testing = mic.phase !== "off";
	const raw = useRecording(connection === "Ready");
	const saved = raw.snapshot?.phase === "stopped" && !active && !testing;
	const s =
		saved && raw.snapshot
			? {
					...initial(),
					phase: "stopped" as const,
					total: raw.snapshot.reading.elapsed_ms,
					since: raw.snapshot.reading.elapsed_ms,
				}
			: preview;
	const locked = active || testing || raw.active || raw.busy;
	const focused = useShortcuts(active, dispatch);
	const paused = s.phase === "paused";
	const lost = discardedTime(s);
	useEffect(() => {
		invoke<string>("recorder_state")
			.then((state) =>
				setConnection(state === "ready" ? "Ready" : "Unknown recorder state"),
			)
			.catch(() => setConnection("Recorder unavailable"));
	}, []);
	const controls = [
		["extended", "Extended Retake", SkipBack],
		["retake", "Retake", RotateCcw],
		["checkpoint", "Checkpoint", Bookmark],
		["pause", paused ? "Resume" : "Pause", paused ? Play : Pause],
		["stop", "Stop", Square],
	] as const;
	const stats = [
		["Total Duration", clock(s.total), Clock3],
		["Discarded Audio", clock(lost), Trash2],
		["Retakes", s.retakes, RotateCcw],
		["Current Block", clock(s.total - s.since), Timer],
	] as const;
	return (
		<>
			<header>
				<strong>
					<AudioLines color="#75e8b6" size={26} />
					Retake Studio
				</strong>
				<nav aria-label="Main">
					{pages.map(([label, Icon]) => (
						<button
							type="button"
							key={label}
							aria-current={page === label ? "page" : undefined}
							disabled={locked && label !== "Recorder"}
							onClick={() => setPage(label)}
						>
							<Icon size={16} />
							{label}
						</button>
					))}
				</nav>
			</header>
			{raw.active ? (
				<RecordingPanel raw={raw} />
			) : page !== "Recorder" ? (
				<main className="empty">
					<h1>{page}</h1>
					<p>
						{page === "Sessions"
							? "Session history is not available yet. RAW files are saved in Music/Retake Studio."
							: "Settings are unavailable in this preview."}
					</p>
					<button type="button" onClick={() => setPage("Recorder")}>
						Back to Recorder
					</button>
				</main>
			) : (
				<main className="recorder">
					<div className="session">
						{active ? (
							<h1>{name.trim() || "Untitled session"}</h1>
						) : (
							<input
								aria-label="Session name"
								placeholder="Session name (optional)"
								value={name}
								onChange={(e) => setName(e.target.value)}
							/>
						)}
						<span className="preview">
							{testing
								? "Microphone · Temporary only"
								: active
									? "Preview · No audio saved"
									: "RAW · 24-bit PCM"}
						</span>
					</div>
					{!active && <Microphone mic={mic} />}
					<div className="time">
						<output data-phase={s.phase}>
							{testing
								? {
										opening: "Connecting",
										off: "Ready",
										monitor: "Monitoring",
										test: "Testing",
										review: "Test ready",
										playing: "Playing",
										closing: "Closing",
									}[mic.phase]
								: s.phase === "idle"
									? connection
									: paused
										? "Paused"
										: active
											? "Recording"
											: "Stopped"}
						</output>
						<div className="digits">{clock(s.total - lost, true)}</div>
						<span>{saved ? "RAW Duration" : "Clean Audio"}</span>
					</div>
					<Signal
						session={s}
						reading={saved ? raw.snapshot?.reading : mic.reading}
					/>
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
					<footer>
						<div aria-live="polite" className="feedback">
							{active && !focused ? (
								<span className="warning">
									Shortcuts inactive · Focus this window to resume
								</span>
							) : (
								feedback?.text
							)}
						</div>
						{active ? (
							<div className="controls" data-focused={focused}>
								{controls.map(([action, label, Icon]) => (
									<button
										key={action}
										aria-label={label}
										aria-keyshortcuts={keys[action]}
										data-action={action}
										data-flash={action === feedback?.action}
										type="button"
										disabled={!enabled(s, action)}
										onClick={() => dispatch(action)}
									>
										<Icon size={17} />
										{label}
										{keys[action] && <kbd>{keys[action]}</kbd>}
									</button>
								))}
							</div>
						) : (
							<>
								{raw.error && (
									<p role="alert" className="raw-path testing">
										{raw.error}
									</p>
								)}
								{raw.snapshot?.phase === "stopped" && !testing && (
									<p className="raw-path">
										Saved RAW · {raw.snapshot.path} ·{" "}
										{clock(raw.snapshot.reading.elapsed_ms, true)}{" "}
										{raw.snapshot.warning}
									</p>
								)}
								<div className="start-actions">
									<button
										type="button"
										className="start"
										disabled={
											testing || raw.busy || !mic.id || connection !== "Ready"
										}
										onClick={() =>
											raw.command("start", { id: mic.id, title: name })
										}
									>
										<span />
										{raw.busy ? "Starting…" : "Start Recording"}
									</button>
									<button
										type="button"
										disabled={testing || raw.busy || connection !== "Ready"}
										onClick={() => {
											raw.clearSaved();
											dispatch("start");
										}}
									>
										Try Controls
									</button>
								</div>
							</>
						)}
					</footer>
				</main>
			)}
		</>
	);
}
