// @vitest-environment jsdom
import { fireEvent, renderHook } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { expect, it, vi } from "vitest";
import { useShortcuts } from "./shortcuts";

it("handles focus loss as soon as the recorder mounts", () => {
	const dispatch = vi.fn();
	const { result, unmount } = renderHook(() => {
		const focused = useShortcuts(true, dispatch);
		// Lose focus after the recorder commits, before passive effects run.
		useLayoutEffect(() => {
			window.dispatchEvent(new Event("blur"));
		}, []);
		return focused;
	});
	try {
		expect(result.current).toBe(false);
		fireEvent.keyDown(window, { key: "d" });
		expect(dispatch).not.toHaveBeenCalled();
		fireEvent.focus(window);
		fireEvent.keyDown(window, { key: "d" });
		expect(dispatch).toHaveBeenCalledExactlyOnceWith("checkpoint");
	} finally {
		unmount();
	}
});
