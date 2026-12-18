import { useEffect, useRef, useState } from "react";
import { useShortcuts } from "../shared/shortcuts";
import { type Action, clock } from "../shared/timeline";
import { ReadingBlocks } from "./ReadingBlocks";
import { Controls, Statistics } from "./RecorderControls";
import { Signal } from "./Signal";
import { wavLabel } from "./useMicrophone";
import { timeline, type useRecording } from "./useRecording";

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
			<p>Stop recording, save RAW and export Clean before quitting?</p>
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
					{raw.exporting ? "Exporting…" : "Stop and Save"}
				</button>
			</div>
		</dialog>
	);
}

export function RecordingPanel({ raw }: Props) {
	const snapshot = raw.snapshot;
	const paused = snapshot?.phase === "paused";
	const waiting = paused && snapshot?.input_ready === false;
	function dispatch(action: Action) {
		if (waiting && action === "pause") return;
		if (action === "pause") void raw.command(paused ? "resume" : "pause");
		else if (action === "stop") void raw.command("stop");
		else raw.edit(action);
	}
	const focused = useShortcuts(!raw.confirm && !raw.busy, dispatch);
	const last = snapshot?.last_edit;
	const sequence = last?.sequence;
	const [visible, setVisible] = useState<number>();
	useEffect(() => {
		if (sequence === undefined) return;
		setVisible(sequence);
		const timer = setTimeout(() => setVisible(undefined), 2000);
		return () => clearTimeout(timer);
	}, [sequence]);
	if (!snapshot) return null;
	const { phase, title, path, reading, warning, frames, discarded_frames } =
		snapshot;
	const session = timeline(snapshot);
	const flash = last && visible === sequence ? last.action : undefined;
	const message =
		flash === "checkpoint"
			? "Checkpoint created"
			: flash && last
				? `${flash === "extended" ? "Previous" : "Retake"} · ${(last.discarded / reading.rate).toFixed(1)} s discarded`
				: null;
	return (
		<main className="recorder">
			<div className="session">
				<h1 title={path}>{title}</h1>
				<span className="session-format">
					{wavLabel(snapshot.wav)} ·{" "}
					{clock(snapshot.remaining_seconds * 1000, true)} remaining
				</span>
			</div>
			<div className="time">
				<output data-phase={phase}>
					{raw.exporting ? "Exporting" : paused ? "Paused" : "Recording"}
				</output>
				<div className="digits">
					{clock(((frames - discarded_frames) * 1000) / reading.rate, true)}
				</div>
				<span>Clean Audio</span>
			</div>
			<Signal session={session} reading={reading} />
			<Statistics
				session={session}
				rate={reading.rate}
				lost={discarded_frames}
			/>
			{snapshot.remaining_seconds <= 300 && (
				<p role="alert" className="testing">
					{snapshot.capacity_limit} limit approaching. Recording will stop
					automatically.
				</p>
			)}
			{waiting && (
				<p role="status" className="testing">
					Waiting for the original microphone and format…
				</p>
			)}
			{paused && snapshot.input_ready && warning && (
				<p role="status">Original input available. Press Resume to continue.</p>
			)}
			{(warning || raw.error) && (
				<p role="alert" className="testing">
					{raw.error || warning}
				</p>
			)}
			<footer>
				<ReadingBlocks
					session={session}
					rate={reading.rate}
					removed={flash ? (last ?? undefined) : undefined}
				/>
				<div className="feedback" aria-live="polite">
					{focused && message}
					{!focused && (
						<span className="warning">
							Shortcuts inactive · Focus this window to resume
						</span>
					)}
				</div>
				<Controls
					rate={reading.rate}
					session={session}
					dispatch={dispatch}
					focused={focused}
					flash={flash}
					sequence={sequence}
					busy={raw.busy}
					waiting={waiting}
				/>
			</footer>
			{raw.confirm && <CloseDialog raw={raw} />}
		</main>
	);
}
