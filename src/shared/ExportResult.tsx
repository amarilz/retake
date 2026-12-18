import { useEffect, useRef } from "react";
import type { ExportAction, Outcome } from "../recorder/useRecording";

export function ExportResult({
	result,
	busy,
	error,
	recover,
}: {
	result: Outcome | null | undefined;
	busy: boolean;
	error: string;
	recover: (action: ExportAction) => Promise<void>;
}) {
	const dialog = useRef<HTMLDialogElement>(null);
	const conflict = result?.status === "conflict";
	const needsAction = conflict || result?.status === "failed";
	useEffect(() => {
		if (needsAction) dialog.current?.showModal();
	}, [needsAction]);
	if (!result) return null;
	if (result.status === "empty")
		return (
			<p role="status" className="raw-path">
				No clean audio
			</p>
		);
	if (result.status === "cancelled")
		return (
			<p role="status" className="raw-path">
				Clean export cancelled
			</p>
		);
	if (result.status === "saved")
		return (
			<>
				<p role="status" className="raw-path">
					Saved Clean · {result.path}
				</p>
				{result.warning && <p role="alert">{result.warning}</p>}
			</>
		);
	const button = (action: ExportAction, label: string) => (
		<button type="button" disabled={busy} onClick={() => recover(action)}>
			{label}
		</button>
	);
	return (
		<dialog
			ref={dialog}
			aria-labelledby="export-heading"
			className="w-lg"
			onCancel={(e) => {
				e.preventDefault();
				void recover("cancel");
			}}
		>
			<h2 id="export-heading">
				{busy
					? "Exporting…"
					: conflict
						? "File already exists"
						: "Export Failed"}
			</h2>
			<p className="wrap-anywhere">
				{conflict
					? result.path
					: result.status === "failed"
						? result.message
						: null}
			</p>
			<p>Your RAW recording is saved.</p>
			{error && <p role="alert">{error}</p>}
			<div className="flex flex-wrap gap-2">
				{button("cancel", "Cancel")}
				{conflict ? (
					<>
						{button("keep", "Keep Both")}
						{button("replace", "Replace")}
					</>
				) : (
					<>
						{button("open", "Open Folder")}
						{button("choose", "Choose Destination")}
						{button("retry", "Retry")}
					</>
				)}
			</div>
		</dialog>
	);
}
