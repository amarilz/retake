export const defaults = {
	device: "",
	folder: null as string | null,
	rate: 48000,
	channels: 1,
	fade_ms: 7,
	radius_seconds: 3,
	bindings: { extended: "A", retake: "S", checkpoint: "D", pause: "Space" },
};
export type Preferences = typeof defaults;
export type Bindings = Preferences["bindings"];
export function normalizeKey(key: string) {
	if (key === " " || key === "Space") return "Space";
	const upper = key.toUpperCase();
	return [...upper].length === 1 ? upper : key;
}
