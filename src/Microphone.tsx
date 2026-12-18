import { Mic, RefreshCw } from "lucide-react";
import type { useMicrophone } from "./useMicrophone";

export function Microphone({
	mic: m,
}: {
	mic: ReturnType<typeof useMicrophone>;
}) {
	const { phase: p, reading: r } = m;
	const seconds = Math.max(0, 5 - Math.floor((r?.elapsed_ms ?? 0) / 1000));
	return (
		<>
			<div className="mic">
				<Mic size={16} aria-hidden="true" />
				<select
					aria-label="Microphone"
					value={m.id}
					disabled={p !== "off"}
					onChange={(e) => m.setId(e.target.value)}
				>
					{m.unavailable && (
						<option value="">Selected microphone unavailable</option>
					)}
					{!m.unavailable && !m.devices.length && (
						<option value="">No microphone found</option>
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
						<button
							type="button"
							disabled={!m.id}
							onClick={() => m.start(false)}
						>
							Monitor
						</button>
						<button
							type="button"
							disabled={!m.id}
							onClick={() => m.start(true)}
						>
							Test Microphone
						</button>
					</>
				)}
				{p === "opening" && <span>Opening microphone…</span>}
				{p === "closing" && <span>Closing microphone…</span>}
				{p === "monitor" && (
					<button type="button" onClick={m.stop}>
						Stop Monitoring
					</button>
				)}
				{p === "test" && (
					<>
						<span className="testing">Test · {seconds}s</span>
						<button type="button" onClick={m.stop}>
							Cancel
						</button>
					</>
				)}
				{p === "review" && (
					<>
						<button type="button" onClick={m.play}>
							Play Test
						</button>
						<button type="button" onClick={m.discard}>
							Discard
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
