import { Pause, Play, Square } from "lucide-react";
import { useEffect, useRef } from "react";
import { clock, initial } from "./preview";
import { Signal } from "./Signal";
import { useShortcuts } from "./shortcuts";
import type { useRecording } from "./useRecording";

type Props = { raw: ReturnType<typeof useRecording> };

function CloseDialog({ raw }: Props) {
	const ref = useRef<HTMLDialogElement>(null);
	useEffect(() => {
		ref.current?.showModal();
	}, []);
	return (
		<dialog
			ref={ref}
			aria-labelledby="quit-title"
			onCancel={(e) => {
				e.preventDefault();
				void raw.command("cancel_close");
			}}
		>
			<h2 id="quit-title">Recording in progress</h2>
			<p>Stop recording and save the RAW file before quitting?</p>
			<div className="flex gap-3">
				<button
					type="button"
					disabled={raw.busy}
					onClick={() => raw.command("cancel_close")}
				>
					Continue Recording
				</button>
				<button
					type="button"
					disabled={raw.busy}
					onClick={() => raw.command("save_and_quit")}
				>
					Stop and Save
				</button>
			</div>
		</dialog>
	);
}

export function RecordingPanel({ raw }: Props) {
	const snapshot = raw.snapshot;
	const paused = snapshot?.phase === "paused";
	const toggle = () => raw.command(paused ? "resume" : "pause");
	const focused = useShortcuts(!raw.confirm && !raw.busy, (action) => {
		if (action === "pause") void toggle();
	});
	if (!snapshot) return null;
	const { phase, title, path, reading, warning } = snapshot;
	const total = reading.elapsed_ms;
	const session = { ...initial(), phase, total };
	return (
		<main className="recorder">
			<div className="session">
				<h1>{title}</h1>
				<span className="preview">RAW · 24-bit PCM</span>
			</div>
			<div className="time">
				<output data-phase={phase}>{paused ? "Paused" : "Recording"}</output>
				<div className="digits">{clock(total, true)}</div>
				<span>RAW Duration</span>
			</div>
			<Signal session={session} reading={reading} />
			<p className="raw-path">{path}</p>
			{(warning || raw.error) && (
				<p role="alert" className="testing">
					{raw.error || warning}
				</p>
			)}
			<footer>
				<div className="feedback">
					{!focused && (
						<span className="warning">
							Shortcuts inactive · Focus this window to resume
						</span>
					)}
				</div>
				<div className="raw-controls" data-focused={focused}>
					<button
						type="button"
						aria-label={paused ? "Resume" : "Pause"}
						aria-keyshortcuts="Space"
						disabled={raw.busy}
						onClick={toggle}
					>
						{paused ? <Play size={16} /> : <Pause size={16} />}
						{paused ? "Resume" : "Pause"}
						<kbd>Space</kbd>
					</button>
					<button
						type="button"
						data-action="stop"
						disabled={raw.busy}
						onClick={() => raw.command("stop")}
					>
						<Square size={16} />
						Stop
					</button>
				</div>
			</footer>
			{raw.confirm && <CloseDialog raw={raw} />}
		</main>
	);
}
