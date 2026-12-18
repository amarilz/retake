import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

export type Device = {
	formats?: { rate: number; channels: number }[];
	id: string;
	name: string;
	is_default: boolean;
};
export type Reading = {
	rate: number;
	channels: number;
	format: string;
	elapsed_ms: number;
	complete: boolean;
	meter: { dbfs: number; clipping: boolean; waveform: [number, number][] };
};
type Phase =
	"off" | "opening" | "monitor" | "test" | "closing" | "review" | "playing";

export function useMicrophone(ready: boolean, preferred = "") {
	const [devices, setDevices] = useState<Device[]>([]);
	const [override, setId] = useState<string>();
	const requested = override ?? preferred;
	const unavailable = !!requested && !devices.some((d) => d.id === requested);
	const id = unavailable
		? ""
		: requested ||
			(devices.find((d) => d.is_default)?.id ?? devices[0]?.id ?? "");
	const [phase, setPhase] = useState<Phase>("off");
	const [reading, setReading] = useState<Reading>();
	const [error, setError] = useState("");
	const clip = useRef<ArrayBuffer | null>(null);
	const player = useRef<AudioContext | null>(null);
	const generation = useRef(0);

	const refresh = useCallback(async () => {
		setError("");
		try {
			const inputs = await invoke<Device[]>("list_inputs");
			setDevices(inputs);
		} catch (e) {
			setError(String(e));
		}
	}, []);
	useEffect(() => {
		if (ready) void refresh();
	}, [ready, refresh]);

	const discard = useCallback(() => {
		generation.current++;
		clip.current = null;
		const context = player.current;
		player.current = null;
		if (context) void context.close();
		setReading(undefined);
		setPhase("off");
	}, []);

	const stop = useCallback(async () => {
		const n = ++generation.current;
		setPhase("closing");
		try {
			await invoke("stop_monitor");
		} catch (e) {
			setError(String(e));
		}
		if (n === generation.current) discard();
	}, [discard]);

	const start = useCallback(
		async (test: boolean) => {
			const n = ++generation.current;
			setPhase("opening");
			setError("");
			setReading(undefined);
			try {
				await invoke("start_monitor", { id, test });
				if (n !== generation.current) {
					await invoke("stop_monitor");
					return;
				}
				setPhase(test ? "test" : "monitor");
			} catch (e) {
				setError(String(e));
				setPhase("off");
			}
		},
		[id],
	);

	useEffect(() => {
		if (phase !== "monitor" && phase !== "test") return;
		let timeout: number;
		const n = generation.current;
		async function poll() {
			try {
				const result = await invoke<Reading | null>("read_monitor");
				if (n !== generation.current) return;
				if (result) setReading(result);
				if (result?.complete) {
					const wav = await invoke<ArrayBuffer>("finish_test");
					if (n !== generation.current) return;
					clip.current = wav;
					setPhase("review");
					return;
				}
				timeout = window.setTimeout(poll, 45);
			} catch (e) {
				if (n !== generation.current) return;
				setError(String(e));
				void stop();
			}
		}
		void poll();
		return () => clearTimeout(timeout);
	}, [phase, stop]);

	async function play() {
		const data = clip.current;
		if (!data) return;
		const n = generation.current;
		setPhase("playing");
		try {
			const context = new AudioContext();
			player.current = context;
			await context.resume();
			const buffer = await context.decodeAudioData(data);
			if (n !== generation.current) return;
			const source = context.createBufferSource();
			source.buffer = buffer;
			source.connect(context.destination);
			source.onended = () => {
				if (n === generation.current) discard();
			};
			source.start();
		} catch (e) {
			if (n === generation.current) {
				setError(`Playback failed: ${e}`);
				discard();
			}
		}
	}

	useEffect(
		() => () => {
			generation.current++;
			clip.current = null;
			void player.current?.close();
			if (ready) void invoke("stop_monitor")?.catch(() => {});
		},
		[ready],
	);

	return {
		unavailable,
		devices,
		id,
		setId,
		phase,
		reading,
		error,
		refresh,
		start,
		stop,
		play,
		discard,
	};
}
