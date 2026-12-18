import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

export type WavFormat = {
	rate: number;
	channels: number;
	bits: number;
	fallback: boolean;
};
export function wavLabel(wav?: WavFormat | null, showFallback = true) {
	if (!wav) return "WAV format unavailable";
	const layout =
		wav.channels === 1
			? "Mono"
			: wav.channels === 2
				? "Stereo"
				: `${wav.channels} ch`;
	return `${showFallback && wav.fallback ? "Fallback · " : ""}${wav.rate / 1000} kHz · ${layout} · ${wav.bits}-bit PCM`;
}
export type Device = {
	wav: WavFormat | null;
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
type Phase = "off" | "opening" | "test" | "closing" | "playing";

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

	const start = useCallback(async () => {
		const n = ++generation.current;
		setPhase("opening");
		setError("");
		setReading(undefined);
		try {
			// Resume during the click so WebKit permits playback after capture.
			const context = new AudioContext();
			player.current = context;
			await context.resume();
			if (n !== generation.current) return;
			await invoke("start_monitor", { id });
			if (n !== generation.current) {
				await invoke("stop_monitor");
				return;
			}
			setPhase("test");
		} catch (e) {
			if (n !== generation.current) return;
			setError(String(e));
			discard();
		}
	}, [id, discard]);

	useEffect(() => {
		if (phase !== "test") return;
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
					setPhase("playing");
					const context = player.current;
					if (!context) throw new Error("Audio output unavailable");
					const buffer = await context.decodeAudioData(wav);
					if (n !== generation.current) return;
					const source = context.createBufferSource();
					source.buffer = buffer;
					source.connect(context.destination);
					source.onended = () => {
						if (n === generation.current) discard();
					};
					source.start();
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
	}, [phase, stop, discard]);

	useEffect(
		() => () => {
			generation.current++;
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
		discard,
	};
}
