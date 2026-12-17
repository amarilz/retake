import { invoke } from "@tauri-apps/api/core";
import { AudioLines } from "lucide-react";
import { useEffect, useState } from "react";

export function App() {
	const [status, setStatus] = useState("Connecting…");
	useEffect(() => {
		invoke<string>("recorder_state")
			.then((state) =>
				setStatus(state === "ready" ? "Ready" : "Unknown recorder state"),
			)
			.catch(() => setStatus("Recorder unavailable"));
	}, []);

	return (
		<main className="grid min-h-screen place-items-center bg-[#111315] text-zinc-100">
			<section className="flex flex-col items-center gap-5">
				<AudioLines aria-hidden="true" size={60} className="text-[#75e8b6]" />
				<h1 className="text-4xl font-semibold tracking-tight">Retake Studio</h1>
				<output className="rounded-full border border-white/10 bg-white/5 px-4 py-1.5 text-sm text-zinc-300">
					{status}
				</output>
			</section>
		</main>
	);
}
