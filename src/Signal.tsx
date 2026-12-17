import { useLayoutEffect, useRef } from "react";
import type { Preview } from "./preview";

import type { Reading } from "./useMicrophone";

type Paint = (
	ctx: CanvasRenderingContext2D,
	width: number,
	height: number,
) => void;
function draw(canvas: HTMLCanvasElement, paint: Paint) {
	const ctx = canvas.getContext("2d");
	if (!ctx) return;
	const { width, height } = canvas.getBoundingClientRect();
	const scale = window.devicePixelRatio || 1;
	if (
		canvas.width !== Math.round(width * scale) ||
		canvas.height !== Math.round(height * scale)
	) {
		canvas.width = Math.round(width * scale);
		canvas.height = Math.round(height * scale);
	}
	ctx.setTransform(scale, 0, 0, scale, 0, 0);
	ctx.clearRect(0, 0, width, height);
	paint(ctx, width, height);
}
function Plot({ label, paint }: { label: string; paint: Paint }) {
	const ref = useRef<HTMLCanvasElement>(null);
	const latest = useRef(paint);
	useLayoutEffect(() => {
		latest.current = paint;
		if (ref.current) draw(ref.current, paint);
	}, [paint]);
	useLayoutEffect(() => {
		const canvas = ref.current;
		if (!canvas || typeof ResizeObserver === "undefined") return;
		const observer = new ResizeObserver(() => draw(canvas, latest.current));
		observer.observe(canvas);
		return () => observer.disconnect();
	}, []);
	return (
		<canvas aria-label={label} ref={ref} className="block h-full w-full" />
	);
}

// A fixed time coordinate always produces the same synthetic amplitude.
function amplitude(t: number) {
	const envelope = Math.abs(Math.cos(t / 430) * Math.sin(t / 870)) ** 0.7;
	return (
		0.02 +
		envelope *
			(0.25 + 0.65 * Math.abs(Math.sin(t * 0.153) * Math.cos(t * 0.035)))
	);
}

export function paintWave(
	ctx: CanvasRenderingContext2D,
	w: number,
	h: number,
	time: number,
	samples?: [number, number][],
) {
	ctx.fillStyle = "#2a3235";
	for (let x = 0; x < w; x += w / 12) ctx.fillRect(x, 0, 1, h);
	ctx.fillRect(0, h / 2, w, 1);
	ctx.fillStyle = "#70dfb5";
	if (samples) {
		const step = w / 600;
		samples.forEach(([low, high], index) => {
			const top = ((1 - Math.min(1, Math.max(high, 0))) * h) / 2;
			const bottom = ((1 - Math.max(-1, Math.min(low, 0))) * h) / 2;
			ctx.fillRect(
				w - (samples.length - index) * step,
				top,
				Math.max(1, step),
				Math.max(1, bottom - top),
			);
		});
		return;
	}
	for (let x = w - 2; x >= 0; x -= 3) {
		const magnitude = amplitude(time - ((w - x) * 12000) / w);
		ctx.fillRect(x, ((1 - magnitude) * h) / 2, 2, h * magnitude);
	}
}

export function paintTimeline(
	ctx: CanvasRenderingContext2D,
	w: number,
	h: number,
	s: Preview,
) {
	const y = (h - 8) / 2;
	ctx.fillStyle = s.total ? "#66d8a9" : "#33393e";
	ctx.fillRect(0, y, w, 8);
	if (!s.total) return;
	const scale = w / s.total;
	ctx.fillStyle = "#ff777a";
	for (const { start, end } of s.discarded)
		ctx.fillRect(start * scale, y, (end - start) * scale, 8);
	ctx.fillStyle = "#ffcb73";
	for (const { end } of s.confirmed)
		ctx.fillRect(Math.min(w - 3, end * scale), 1, 2, h - 2);
	ctx.fillStyle = "#fff";
	ctx.fillRect(w - 2, 0, 2, h);
}

export function Signal({
	session: s,
	reading,
}: {
	session: Preview;
	reading?: Reading;
}) {
	const time = s.total;
	const simulated = s.phase !== "idle" && !reading;
	const level = reading
		? Math.round(reading.meter.dbfs)
		: !simulated
			? -120
			: -30 + Math.round(20 * amplitude(time));
	return (
		<>
			<section className="signal">
				<div className="flex items-center justify-between">
					<span>Input waveform</span>
					<span>
						{reading
							? `${reading.rate} Hz · ${reading.channels} ch · ${reading.format}`
							: simulated
								? "12 s · Simulated"
								: "Microphone off"}
					</span>
				</div>
				<div className="wave">
					<Plot
						label={
							simulated ? "Simulated input waveform" : "Microphone waveform"
						}
						paint={(ctx, w, h) =>
							paintWave(
								ctx,
								w,
								h,
								time,
								simulated ? undefined : (reading?.meter.waveform ?? []),
							)
						}
					/>
				</div>
				<div className="flex items-center gap-4">
					<span>Input level</span>
					{reading?.meter.clipping && <strong className="testing">CLIP</strong>}
					<div className="h-1.5 flex-1 overflow-hidden rounded-full bg-zinc-700">
						<div
							className="h-full bg-emerald-300"
							style={{
								width: `${Math.min(100, Math.max(0, ((60 + level) * 100) / 60))}%`,
							}}
						/>
					</div>
					<span className="font-mono">{level <= -120 ? "−∞" : level} dBFS</span>
				</div>
			</section>
			<section className="timeline">
				<div className="flex items-center justify-between">
					<span>Session timeline</span>
					<div className="flex gap-3">
						<span>
							<i className="text-[#66d8a9]">●</i> Kept
						</span>
						<span>
							<i className="text-[#ff777a]">●</i> Discarded
						</span>
						<span>
							<i className="text-[#ffcb73]">▏</i> Checkpoint
						</span>
					</div>
				</div>
				<div className="h-5">
					<Plot
						label="Session timeline"
						paint={(ctx, w, h) => paintTimeline(ctx, w, h, s)}
					/>
				</div>
			</section>
		</>
	);
}
