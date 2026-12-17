import { useEffect, useState } from "react";
import type { Action } from "./preview";

export const keys: Partial<Record<Action, string>> = {
	extended: "A",
	retake: "S",
	checkpoint: "D",
	pause: "Space",
};

export function useShortcuts(
	active: boolean,
	dispatch: (action: Action) => void,
) {
	const [focused, setFocused] = useState(true);
	useEffect(() => {
		let available = focused;
		function blur() {
			available = false;
			setFocused(false);
		}
		function focus() {
			available = true;
			setFocused(true);
		}
		function keydown(event: KeyboardEvent) {
			if (
				!active ||
				!available ||
				event.defaultPrevented ||
				event.isComposing ||
				event.altKey ||
				event.metaKey ||
				event.ctrlKey ||
				event.shiftKey
			)
				return;
			const target = event.target;
			if (
				target instanceof HTMLElement &&
				(target.isContentEditable ||
					target.closest("input,textarea,select,[contenteditable]"))
			)
				return;
			const key = event.key === " " ? "Space" : event.key.toUpperCase();
			const action = (Object.keys(keys) as Action[]).find(
				(action) => keys[action] === key,
			);
			if (!action) return;
			event.preventDefault();
			if (!event.repeat) dispatch(action);
		}
		window.addEventListener("keydown", keydown);
		window.addEventListener("blur", blur);
		window.addEventListener("focus", focus);
		return () => {
			window.removeEventListener("keydown", keydown);
			window.removeEventListener("blur", blur);
			window.removeEventListener("focus", focus);
		};
	}, [active, dispatch, focused]);
	return focused;
}
