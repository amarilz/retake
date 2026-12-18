import { invoke } from "@tauri-apps/api/core";
import { AudioLines, Folder, Settings2 } from "lucide-react";
import { useEffect, useState } from "react";
import version from "../VERSION?raw";
import { Microphone } from "./recorder/Microphone";
import { Statistics } from "./recorder/RecorderControls";
import { RecordingPanel } from "./recorder/RecordingPanel";
import { Signal } from "./recorder/Signal";
import { useMicrophone, wavLabel } from "./recorder/useMicrophone";
import { timeline, useRecording } from "./recorder/useRecording";
import { type Entry, Sessions } from "./sessions/Sessions";
import { Settings } from "./settings/Settings";
import { ExportResult } from "./shared/ExportResult";
import { defaults, type Preferences } from "./shared/preferences";
import { ShortcutContext } from "./shared/shortcuts";
import { clock, emptyTimeline } from "./shared/timeline";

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
	const raw = useRecording(connection === "Ready");
	const mic = useMicrophone(
		connection === "Ready",
		preferences.device,
		page === "Recorder" && !raw.active,
	);
	const [deviceError, setDeviceError] = useState("");
	async function selectDevice(device: string) {
		const next = { ...preferences, device };
		setPreferences(next);
		setDeviceError("");
		if (settingsError) {
			setDeviceError(
				"Microphone selected for this launch only. Restore settings to save changes.",
			);
			return;
		}
		setPageBusy(true);
		try {
			await invoke("save_preferences", { preferences: next });
		} catch (e) {
			setDeviceError(
				`Microphone selected but could not be saved: ${String(e)}`,
			);
		} finally {
			setPageBusy(false);
		}
	}
	const testing = mic.phase !== "off";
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
	const saved = raw.snapshot?.phase === "stopped" && !testing;
	const recorded = saved ? raw.snapshot : undefined;
	const s = recorded ? timeline(recorded) : emptyTimeline();
	const rate = recorded?.reading.rate ?? 1000;
	const locked = testing || raw.active || raw.busy;
	const lost = recorded?.discarded_frames ?? 0;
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
					<span>
						Retake
						<small className="text-xs font-medium tracking-normal text-gray-400">
							V{version.trim()}
						</small>
					</span>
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
				<Sessions
					onDeleted={(folder) => {
						if (recorded?.path.split("/").at(-2) === folder) raw.clearSaved();
					}}
					onBusy={setPageBusy}
					back={() => setPage("Recorder")}
				/>
			) : page !== "Recorder" ? (
				<Settings
					value={preferences}
					busy={pageBusy}
					setBusy={setPageBusy}
					onSave={(saved) => {
						setPreferences(saved);
						setSettingsError("");
						setDeviceError("");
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
						<input
							aria-label="Session name"
							placeholder="Session name (optional)"
							value={name}
							onChange={(e) => setName(e.target.value)}
						/>
						<span className="session-format">
							{testing
								? "Microphone · Temporary only"
								: wavLabel(
										mic.devices.find((device) => device.id === mic.id)?.wav,
									)}
						</span>
					</div>
					<Microphone mic={mic} saving={pageBusy} onSelect={selectDevice} />
					{deviceError && (
						<p role="alert" className="testing">
							{deviceError}
						</p>
					)}
					<div className="time">
						<output data-phase={s.phase}>
							{testing
								? {
										opening: "Connecting",
										off: "Ready",
										test: "Testing",
										playing: "Playing",
										closing: "Closing",
									}[mic.phase]
								: s.phase === "idle"
									? connection
									: "Stopped"}
						</output>
						<div className="digits">
							{clock(((s.total - lost) * 1000) / rate, true)}
						</div>
						<span>Clean Audio</span>
					</div>
					<Signal session={s} reading={recorded?.reading ?? mic.reading} />
					<Statistics session={s} rate={rate} lost={lost} />
					<footer>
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
						{recorded && (
							<p className="raw-path">
								Saved RAW · {recorded.path} ·{" "}
								{clock(recorded.reading.elapsed_ms, true)} ·{" "}
								{wavLabel(recorded.wav)} {recorded.warning}
							</p>
						)}

						<button
							type="button"
							className="start"
							disabled={
								testing || raw.busy || !mic.id || connection !== "Ready"
							}
							onClick={() => raw.command("start", { id: mic.id, title: name })}
						>
							<span />
							{raw.busy && !saved ? "Starting…" : "Start Recording"}
						</button>
					</footer>
				</main>
			)}
		</ShortcutContext.Provider>
	);
}
