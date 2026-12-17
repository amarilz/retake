import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, FolderOpen, Pencil, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { clock } from "./preview";

type Entry = {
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

export function Sessions({ back }: { back: () => void }) {
	const [entries, setEntries] = useState<Entry[]>([]);

	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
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
	async function command(folder: string, action: "open" | "rename") {
		setBusy(true);
		setError("");
		try {
			await invoke("session_command", {
				folder,
				action,
				...(action === "rename" ? { title: title.trim() } : {}),
			});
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
			<div className="flex items-center justify-between gap-3">
				<h1>Sessions</h1>
				<button
					type="button"
					disabled={loading || busy}
					onClick={() => {
						setEditing("");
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
								{row.created_at && (
									<time dateTime={row.created_at}>
										{date.format(new Date(row.created_at))}
									</time>
								)}
							</div>
							<span className="session-state" data-state={row.status}>
								{row.status}
							</span>
						</div>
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
							</div>
						</div>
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
			<button type="button" onClick={back}>
				<ArrowLeft size={15} />
				Back to Recorder
			</button>
		</main>
	);
}
