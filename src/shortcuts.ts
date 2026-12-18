import { createContext, useContext, useEffect, useState } from "react";
import { type Bindings, defaults, normalizeKey } from "./preferences";
import type { Action } from "./preview";
export const ShortcutContext = createContext<Bindings>(defaults.bindings);
export function useShortcuts(
	active: boolean,
	dispatch: (action: Action) => void,
	bindings?: Bindings,
) {
	const context = useContext(ShortcutContext);
	const keys = bindings ?? context;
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
			const key = normalizeKey(event.key);
			const action = (Object.keys(keys) as (keyof Bindings)[]).find(
				(action) => normalizeKey(keys[action]) === key,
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
	}, [active, dispatch, focused, keys]);
	return focused;
}
