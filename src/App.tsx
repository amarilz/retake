import { invoke } from "@tauri-apps/api/core";
import { AudioLines, Folder, Settings2 } from "lucide-react";
import { useEffect, useState } from "react";
import version from "../VERSION?raw";
import { ExportResult } from "./ExportResult";
import { Microphone } from "./Microphone";
import { defaults, type Preferences } from "./preferences";
import { clock, discardedTime, running } from "./preview";
import { Controls, Statistics } from "./RecorderControls";
import { RecordingPanel } from "./RecordingPanel";
import { type Entry, Sessions } from "./Sessions";
import { Settings } from "./Settings";
import { Signal } from "./Signal";
import { ShortcutContext, useShortcuts } from "./shortcuts";
import { useMicrophone } from "./useMicrophone";
import { usePreview } from "./usePreview";
import { timeline, useRecording } from "./useRecording";

const pages = [
	["Recorder", AudioLines],
	["Sessions", Folder],
	["Settings", Settings2],
] as const;

export function App() {
	const [preferences, setPreferences] = useState(defaults);
	const [settingsError, setSettingsError] = useState("");
	const [connection, setConnection] = useState("Connecting…");
	const [pageBusy, setPageBusy] = useState(false);
	const [page, setPage] = useState<string>("Recorder");
	const [name, setName] = useState("");
	const { session: preview, dispatch, feedback } = usePreview();
	const active = running(preview);
	const mic = useMicrophone(connection === "Ready", preferences.device);
	const testing = mic.phase !== "off";
	const raw = useRecording(connection === "Ready");
	const [scanError, setScanError] = useState("");
	const [pending, setPending] = useState(false);
	const ready = connection === "Ready";
	useEffect(() => {
		if (!ready) return;
		let current = true;
		async function check() {
			try {
				const rows = await invoke<Entry[]>("list_sessions");
				if (current)
					setPending(
						rows?.some((row) => row.status === "Interrupted") ?? false,
					);
			} catch (e) {
				if (current)
					setScanError(
						`Cannot check ${preferences.folder ?? "the recording folder"} for interrupted sessions. ${String(e)}`,
					);
			}
		}
		setPending(false);
		setScanError("");
		void check();
		return () => {
			current = false;
		};
	}, [ready, preferences.folder]);
	const saved = raw.snapshot?.phase === "stopped" && !active && !testing;
	const recorded = saved ? raw.snapshot : undefined;
	const s = recorded ? timeline(recorded) : preview;
	const rate = recorded?.reading.rate ?? 1000;
	const locked = active || testing || raw.active || raw.busy;
	const focused = useShortcuts(active, dispatch, preferences.bindings);
	const paused = s.phase === "paused";
	const lost = recorded?.discarded_frames ?? discardedTime(s);
	useEffect(() => {
		invoke<string>("recorder_state")
			.then(async (state) => {
				if (state !== "ready") {
					setConnection("Unknown recorder state");
					return;
				}
				try {
					setPreferences(await invoke<Preferences>("load_preferences"));
				} catch (e) {
					setSettingsError(String(e));
				}
				setConnection("Ready");
			})
			.catch(() => setConnection("Recorder unavailable"));
	}, []);
	return (
		<ShortcutContext.Provider value={preferences.bindings}>
			<header>
				<strong>
					<AudioLines color="#75e8b6" size={26} />
					Retake
					<small className="text-xs font-medium tracking-normal text-gray-400">
						V{version.trim()}
					</small>
				</strong>
				<nav aria-label="Main">
					{pages.map(([label, Icon]) => (
						<button
							type="button"
							key={label}
							aria-current={page === label ? "page" : undefined}
							disabled={
								connection === "Connecting…" ||
								pageBusy ||
								(locked && label !== "Recorder")
							}
							onClick={() => {
								setPage(label);
								if (label === "Sessions") setPending(false);
							}}
						>
							<Icon size={16} />
							{label}
						</button>
					))}
				</nav>
			</header>
			{settingsError && (
				<p role="alert" className="testing">
					Cannot load settings. Open Settings to restore defaults.{" "}
					{settingsError}
				</p>
			)}
			{raw.active ? (
				<RecordingPanel raw={raw} />
			) : page === "Sessions" ? (
				<Sessions onBusy={setPageBusy} back={() => setPage("Recorder")} />
			) : page !== "Recorder" ? (
				<Settings
					value={preferences}
					devices={mic.devices}
					deviceError={mic.error}
					refresh={mic.refresh}
					busy={pageBusy}
					setBusy={setPageBusy}
					onSave={(saved) => {
						setPreferences(saved);
						setSettingsError("");
						mic.setId(undefined);
						if (saved.folder !== preferences.folder) raw.clearSaved();
					}}
				/>
			) : (
				<main className="recorder">
					{scanError && (
						<p role="alert" className="testing">
							{scanError}
						</p>
					)}
					{pending && !locked && (
						<div className="session" role="status">
							<span>Interrupted recording found</span>
							<button
								type="button"
								onClick={() => {
									setPending(false);
									setPage("Sessions");
								}}
							>
								Review Recovery
							</button>
						</div>
					)}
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
						<div className="digits">
							{clock(((s.total - lost) * 1000) / rate, true)}
						</div>
						<span>Clean Audio</span>
					</div>
					<Signal
						session={s}
						reading={saved ? raw.snapshot?.reading : mic.reading}
					/>
					<Statistics session={s} rate={rate} lost={lost} />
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
							<Controls
								session={s}
								dispatch={dispatch}
								focused={focused}
								flash={feedback?.action}
							/>
						) : (
							<>
								{raw.error && (
									<p role="alert" className="raw-path testing">
										{raw.error}
									</p>
								)}
								{saved && (
									<ExportResult
										result={recorded?.export}
										busy={raw.busy}
										error={raw.error}
										recover={raw.recover}
									/>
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
										{raw.busy && !saved ? "Starting…" : "Start Recording"}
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
		</ShortcutContext.Provider>
	);
}
