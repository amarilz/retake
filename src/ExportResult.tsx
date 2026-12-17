import { useEffect, useRef } from "react";
import type { ExportAction, useRecording } from "./useRecording";

export function ExportResult({
	raw,
}: {
	raw: ReturnType<typeof useRecording>;
}) {
	const result = raw.snapshot?.export;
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
		<button
			type="button"
			disabled={raw.busy}
			onClick={() => raw.recover(action)}
		>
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
				void raw.recover("cancel");
			}}
		>
			<h2 id="export-heading">
				{raw.busy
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
			{raw.error && <p role="alert">{raw.error}</p>}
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
