import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, RefreshCw, RotateCcw } from "lucide-react";
import { useState } from "react";
import {
	type Bindings,
	defaults,
	normalizeKey,
	type Preferences,
} from "./preferences";
import type { Device } from "./useMicrophone";

const actions: [keyof Bindings, string][] = [
	["extended", "Extended Retake"],
	["retake", "Retake"],
	["checkpoint", "Checkpoint"],
	["pause", "Pause / Resume"],
];
type Props = {
	value: Preferences;
	devices: Device[];
	refresh: () => Promise<void>;
	deviceError: string;
	onSave: (settings: Preferences) => void;
	busy: boolean;
	setBusy: (value: boolean) => void;
};

export function Settings({
	value,
	devices,
	refresh,
	deviceError,
	onSave,
	busy,
	setBusy,
}: Props) {
	const [draft, setDraft] = useState(value);
	const [message, setMessage] = useState("");
	const [error, setError] = useState("");
	const input = draft.device
		? devices.find((d) => d.id === draft.device)
		: (devices.find((d) => d.is_default) ?? devices[0]);
	const formats = input?.formats ?? [];
	const selected = formats.findIndex(
		(f) => f.rate === draft.rate && f.channels === draft.channels,
	);
	const keys = Object.values(draft.bindings).map(normalizeKey);
	const duplicate = new Set(keys).size !== keys.length;
	function change(patch: Partial<Preferences>) {
		setDraft({ ...draft, ...patch });
		setMessage("");
		setError("");
	}
	async function save(settings: Preferences) {
		if (busy) return;
		setBusy(true);
		setError("");
		setMessage("");
		try {
			const saved = await invoke<Preferences>("save_preferences", {
				preferences: settings,
			});
			setDraft(saved);
			onSave(saved);
			setMessage(
				settings === defaults ? "Defaults restored" : "Settings saved",
			);
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	}
	async function choose() {
		setBusy(true);
		try {
			const folder = await invoke<string | null>("choose_recording_folder");
			if (folder) change({ folder });
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	}
	return (
		<main className="settings">
			<form
				onSubmit={(e) => {
					e.preventDefault();
					if (!duplicate) void save(draft);
				}}
			>
				<div className="settings-heading">
					<h1>Settings</h1>
					<button type="button" disabled={busy} onClick={() => save(defaults)}>
						<RotateCcw size={14} />
						Restore Defaults
					</button>
				</div>
				<fieldset disabled={busy}>
					<section>
						<h2>Recording</h2>
						<div className="options">
							<label>
								Microphone
								<select
									value={draft.device}
									onChange={(e) => change({ device: e.target.value })}
								>
									<option value="">System default</option>
									{draft.device && !input && (
										<option value={draft.device}>Unavailable microphone</option>
									)}
									{devices.map((d) => (
										<option key={d.id} value={d.id}>
											{d.name}
										</option>
									))}
								</select>
							</label>
							<label>
								Preferred format
								<select
									value={selected}
									disabled={!formats.length}
									onChange={(e) => change(formats[Number(e.target.value)])}
								>
									{selected === -1 && (
										<option value={-1}>
											{draft.rate} Hz · {draft.channels} ch
										</option>
									)}
									{formats.map((f, i) => (
										<option key={`${f.rate}-${f.channels}`} value={i}>
											{f.rate} Hz · {f.channels} ch
										</option>
									))}
								</select>
							</label>
						</div>
						<div className="settings-line">
							<button type="button" onClick={refresh}>
								<RefreshCw size={14} />
								Refresh inputs
							</button>
							<p>
								{!input
									? "Microphone unavailable"
									: selected === -1
										? "Preferred format unavailable. Recorder will use the closest supported format."
										: "24-bit PCM WAV"}
							</p>
						</div>
						{deviceError && <p role="alert">{deviceError}</p>}
						<h3>Recording folder</h3>
						<div className="settings-line">
							<span>{draft.folder ?? "~/Music/Retake Studio"}</span>
							<button type="button" onClick={choose}>
								<FolderOpen size={15} />
								Choose Folder
							</button>
							{draft.folder && (
								<button type="button" onClick={() => change({ folder: null })}>
									Use Default
								</button>
							)}
						</div>
						<p>
							Changing folders updates Sessions and leaves existing files in
							place.
						</p>
					</section>
					<section>
						<h2>Recorder shortcuts</h2>
						<p>Focus a shortcut and press a character or Space.</p>
						<div className="options shortcuts">
							{actions.map(([key, label]) => (
								<label key={key}>
									{label}
									<input
										readOnly
										value={draft.bindings[key]}
										onKeyDown={(e) => {
											if (e.key === "Tab" || e.key === "Escape") return;
											e.preventDefault();
											if (e.repeat || e.nativeEvent.isComposing) return;
											if (
												e.altKey ||
												e.ctrlKey ||
												e.metaKey ||
												e.shiftKey ||
												[...e.key].length !== 1
											) {
												setError(
													"Use a single character or Space without modifiers.",
												);
												setMessage("");
												return;
											}
											change({
												bindings: {
													...draft.bindings,
													[key]: normalizeKey(e.key),
												},
											});
										}}
									/>
								</label>
							))}
						</div>
						{duplicate && <p role="alert">Each shortcut must be unique.</p>}
					</section>
					<section>
						<h2>Export and review</h2>
						<div className="options">
							<label>
								Join fade (ms)
								<input
									type="number"
									min="0"
									max="100"
									required
									value={Number.isNaN(draft.fade_ms) ? "" : draft.fade_ms}
									onChange={(e) => change({ fade_ms: e.target.valueAsNumber })}
								/>
							</label>
							<label>
								Preview radius (seconds)
								<input
									type="number"
									min="1"
									max="30"
									required
									value={
										Number.isNaN(draft.radius_seconds)
											? ""
											: draft.radius_seconds
									}
									onChange={(e) =>
										change({ radius_seconds: e.target.valueAsNumber })
									}
								/>
							</label>
						</div>
						<p>
							Fades apply to new sessions. Preview radius sets the time on each
							side of a join.
						</p>
					</section>
				</fieldset>
				<div className="settings-actions">
					{error ? <p role="alert">{error}</p> : <p role="status">{message}</p>}
					<button type="submit" disabled={busy || duplicate}>
						Save Settings
					</button>
				</div>
			</form>
		</main>
	);
}
