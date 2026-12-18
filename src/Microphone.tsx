import { Mic, RefreshCw } from "lucide-react";
import type { useMicrophone } from "./useMicrophone";

export function Microphone({
	mic: m,
	saving,
	onSelect,
}: {
	mic: ReturnType<typeof useMicrophone>;
	saving: boolean;
	onSelect: (id: string) => void;
}) {
	const { phase: p, reading: r } = m;
	const seconds = Math.max(0, 3 - Math.floor((r?.elapsed_ms ?? 0) / 1000));
	return (
		<>
			<div className="mic">
				<Mic size={16} aria-hidden="true" />
				<select
					aria-label="Microphone"
					value={m.requested}
					disabled={saving || p !== "off"}
					onChange={(e) => onSelect(e.target.value)}
				>
					{m.unavailable && (
						<option value={m.requested}>Selected microphone unavailable</option>
					)}
					{!m.unavailable && !m.devices.length && (
						<option value="">No microphone found</option>
					)}
					{m.devices.length > 0 && (
						<option value="">
							System default ·{" "}
							{m.devices.find((d) => d.is_default)?.name ?? m.devices[0].name}
						</option>
					)}
					{m.devices.map((d) => (
						<option key={d.id} value={d.id}>
							{d.name}
							{d.is_default ? " · Default" : ""}
						</option>
					))}
				</select>
				{p === "off" && (
					<>
						<button
							type="button"
							aria-label="Refresh microphones"
							onClick={m.refresh}
						>
							<RefreshCw size={14} />
						</button>
						<button type="button" disabled={!m.id} onClick={m.start}>
							Test Microphone
						</button>
					</>
				)}
				{p === "opening" && <span>Opening microphone…</span>}
				{p === "closing" && <span>Closing microphone…</span>}
				{p === "test" && (
					<>
						<span className="testing">Test · {seconds}s</span>
						<button type="button" onClick={m.stop}>
							Cancel
						</button>
					</>
				)}
				{p === "playing" && (
					<button type="button" onClick={m.discard}>
						Stop Playback
					</button>
				)}
			</div>
			{m.error && (
				<p role="alert" className="testing">
					{m.error}
				</p>
			)}
		</>
	);
}
