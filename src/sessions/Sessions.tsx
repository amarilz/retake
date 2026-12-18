import { invoke } from "@tauri-apps/api/core";
import {
	ArrowLeft,
	Download,
	FolderOpen,
	Headphones,
	Pencil,
	RefreshCw,
	Trash2,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type WavFormat, wavLabel } from "../recorder/useMicrophone";
import {
	type ExportAction,
	type Outcome,
	resolveExport,
} from "../recorder/useRecording";
import { ExportResult } from "../shared/ExportResult";
import { clock } from "../shared/timeline";
import { SessionPlayer } from "./SessionPlayer";

export type Entry = {
	wav: WavFormat | null;
	id: string | null;
	recovered: boolean;
	folder: string;
	title: string;
	created_at: string | null;
	raw_ms: number;
	clean_ms: number;
	retakes: number;
	status: string;
	can_export: boolean;
	issue: string | null;
};
const date = new Intl.DateTimeFormat("en", {
	dateStyle: "medium",
	timeStyle: "short",
});

function DeleteDialog({
	entry,
	busy,
	cancel,
	confirm,
}: {
	entry: Entry;
	busy: boolean;
	cancel: () => void;
	confirm: () => void;
}) {
	const ref = useRef<HTMLDialogElement>(null);
	useEffect(() => {
		ref.current?.showModal();
	}, []);
	return (
		<dialog
			ref={ref}
			className="w-md wrap-anywhere"
			aria-labelledby="delete-title"
			aria-describedby="delete-description"
			onCancel={(e) => {
				e.preventDefault();
				if (!busy) cancel();
			}}
		>
			<h2 id="delete-title">Delete “{entry.title}”?</h2>
			<p id="delete-description">
				The entire folder <strong>{entry.folder}</strong> will move to the
				Trash, including RAW, Clean and any other files inside. Copies saved
				elsewhere will stay in place.
			</p>
			<div className="flex justify-end gap-2">
				<button type="button" disabled={busy} onClick={cancel}>
					Cancel
				</button>
				<button
					type="button"
					disabled={busy}
					className="text-red-300"
					onClick={confirm}
				>
					{busy ? "Moving…" : "Move to Trash"}
				</button>
			</div>
		</dialog>
	);
}

export function Sessions({
	onDeleted,
	back,
	onBusy,
}: {
	back: () => void;
	onDeleted?: (folder: string) => void;
	onBusy?: (busy: boolean) => void;
}) {
	const [listening, setListening] = useState("");
	const [entries, setEntries] = useState<Entry[]>([]);

	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [busy, setWorking] = useState(false);
	const [exportFolder, setExportFolder] = useState("");
	const [outcome, setOutcome] = useState<Outcome | null>(null);
	function setBusy(value: boolean) {
		setWorking(value);
		onBusy?.(value);
	}
	async function recover(action: ExportAction) {
		if (busy) return;
		setBusy(true);
		setError("");
		try {
			const result = await resolveExport(action);
			if (result) setOutcome(result);
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	}
	const [deleting, setDeleting] = useState<Entry | null>(null);
	async function remove() {
		if (!deleting?.id || busy) return;
		const { folder, id } = deleting;
		setBusy(true);
		setError("");
		try {
			await invoke("delete_session", { folder, id });
			setEntries((rows) => rows.filter((row) => row.folder !== folder));
			if (exportFolder === folder) {
				setOutcome(null);
				setExportFolder("");
			}
			onDeleted?.(folder);
		} catch (e) {
			setError(String(e));
		} finally {
			setDeleting(null);
			setBusy(false);
		}
	}
	const [editing, setEditing] = useState("");
	const [title, setTitle] = useState("");
	useEffect(() => {
		if (!loading) return;
		let current = true;
		setError("");
		invoke<Entry[]>("list_sessions")
			.then((rows) => {
				if (current) setEntries(rows);
			})
			.catch((e) => {
				if (current) setError(String(e));
			})
			.finally(() => {
				if (current) setLoading(false);
			});
		return () => {
			current = false;
		};
	}, [loading]);
	async function command(
		folder: string,
		action: "open" | "rename" | "export" | "recover",
	) {
		setBusy(true);
		setError("");
		try {
			if (action === "export" || action === "recover") {
				setListening("");
				setExportFolder(folder);
				setOutcome(null);
				setEditing("");
			}
			const result = await invoke<Outcome | null>("session_command", {
				folder,
				action,
				...(action === "rename" ? { title: title.trim() } : {}),
			});
			if (action === "recover") {
				setOutcome(result);
				setLoading(true);
			}
			if (action === "export") setOutcome(result ?? { status: "cancelled" });
			if (action === "rename") {
				setEntries((rows) =>
					rows.map((row) =>
						row.folder === folder ? { ...row, title: title.trim() } : row,
					),
				);
				setEditing("");
			}
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	}
	return (
		<main className="library">
			{deleting && (
				<DeleteDialog
					entry={deleting}
					busy={busy}
					cancel={() => setDeleting(null)}
					confirm={remove}
				/>
			)}
			<div className="flex items-center justify-between gap-3">
				<h1>Sessions</h1>
				<button
					type="button"
					disabled={loading || busy}
					onClick={() => {
						setEditing("");
						setOutcome(null);
						setExportFolder("");
						setListening("");
						setLoading(true);
					}}
				>
					<RefreshCw size={15} />
					Refresh
				</button>
			</div>
			{error && <p role="alert">{error}</p>}
			{loading ? (
				<p role="status">Loading sessions…</p>
			) : entries.length === 0 && !error ? (
				<div className="empty">
					<FolderOpen size={36} />
					<h2>No sessions yet</h2>
					<p>Saved recordings will appear here.</p>
				</div>
			) : (
				entries.map((row) => (
					<article key={row.folder} aria-label={row.title}>
						<div className="flex items-start justify-between gap-4">
							<div className="min-w-0">
								<h2>{row.title}</h2>
								{row.wav && (
									<div className="text-sm">{wavLabel(row.wav, false)}</div>
								)}
								{row.created_at && (
									<time dateTime={row.created_at}>
										{date.format(new Date(row.created_at))}
									</time>
								)}
							</div>
							<span className="session-state" data-state={row.status}>
								{row.recovered ? "Recovered · " : ""}
								{row.status}
							</span>
						</div>
						{row.status === "Interrupted" && (
							<p>
								Recovery keeps the original WAV, finalizes available audio and
								exports Clean. Unsaved edits cannot be restored.
							</p>
						)}
						{row.issue && <p className="issue">{row.issue}</p>}
						<div className="session-details">
							{row.created_at && (
								<div className="durations">
									<span>
										RAW <b>{clock(row.raw_ms, true)}</b>
									</span>
									<span>
										Clean <b>{clock(row.clean_ms, true)}</b>
									</span>
									<span>
										Retakes <b>{row.retakes}</b>
									</span>
								</div>
							)}
							<div className="flex flex-wrap gap-2">
								{row.status === "Interrupted" && (
									<button
										type="button"
										disabled={busy}
										onClick={() => command(row.folder, "recover")}
									>
										Recover Session
									</button>
								)}
								{row.created_at && row.status !== "Interrupted" && (
									<button
										type="button"
										aria-expanded={listening === row.folder}
										disabled={busy}
										onClick={() =>
											setListening(listening === row.folder ? "" : row.folder)
										}
									>
										<Headphones size={15} />
										{listening === row.folder ? "Close Player" : "Player"}
									</button>
								)}
								<button
									type="button"
									disabled={busy}
									onClick={() => command(row.folder, "open")}
								>
									<FolderOpen size={15} />
									Open Folder
								</button>
								{row.created_at && row.status !== "Interrupted" && (
									<button
										type="button"
										disabled={busy}
										onClick={() => {
											setEditing(row.folder);
											setTitle(row.title);
										}}
									>
										<Pencil size={14} />
										Rename
									</button>
								)}
								<button
									className="export-clean"
									type="button"
									disabled={busy || !row.can_export}
									onClick={() => command(row.folder, "export")}
								>
									<Download size={15} />
									Export Clean
								</button>
								{row.id && (
									<button
										type="button"
										className="text-red-300"
										disabled={busy}
										onClick={() => {
											setEditing("");
											if (listening === row.folder) setListening("");
											setDeleting(row);
										}}
									>
										<Trash2 size={15} />
										Delete
									</button>
								)}
							</div>
						</div>
						{listening === row.folder && (
							<SessionPlayer
								folder={row.folder}
								hasClean={row.status === "Ready"}
							/>
						)}
						{exportFolder === row.folder && (
							<div className="mt-3">
								{busy && !outcome && <p role="status">Exporting…</p>}
								<ExportResult
									result={outcome}
									busy={busy}
									error={error}
									recover={recover}
								/>
							</div>
						)}
						{editing === row.folder && (
							<form
								className="flex gap-2 mt-4"
								onSubmit={(e) => {
									e.preventDefault();
									if (title.trim() && !busy) void command(row.folder, "rename");
								}}
							>
								<input
									aria-label="Session title"
									className="flex-1 min-w-0"
									value={title}
									disabled={busy}
									onChange={(e) => setTitle(e.target.value)}
								/>
								<button
									type="button"
									disabled={busy}
									onClick={() => setEditing("")}
								>
									Cancel
								</button>
								<button type="submit" disabled={!title.trim() || busy}>
									Save
								</button>
							</form>
						)}
					</article>
				))
			)}
			<button type="button" disabled={busy} onClick={back}>
				<ArrowLeft size={15} />
				Back to Recorder
			</button>
		</main>
	);
}
