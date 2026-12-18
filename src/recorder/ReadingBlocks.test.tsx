// @vitest-environment jsdom
import { render, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { emptyTimeline } from "../shared/timeline";
import { ReadingBlocks } from "./ReadingBlocks";

it("keeps the most recent checkpoints numbered and resets the current block after a retake", () => {
	const session = {
		...emptyTimeline(),
		confirmed: Array.from({ length: 6 }, (_, i) => ({
			start: i * 20,
			end: i * 20 + 10,
		})),
		total: 135,
		since: 110,
	};
	const view = render(<ReadingBlocks session={session} rate={10} />);
	const blocks = () => within(view.getByRole("list")).getAllByRole("listitem");
	expect(blocks()).toHaveLength(6);
	expect(blocks()[0].textContent).toBe("+2 earlier");
	expect(within(blocks()[1]).getByText("#3")).toBeTruthy();
	expect(within(blocks()[1]).getByText("1.0 s")).toBeTruthy();
	expect(within(blocks()[4]).getByText("#6")).toBeTruthy();
	expect(within(blocks()[4]).getByText("1.0 s")).toBeTruthy();
	expect(within(blocks()[5]).getByText("Current")).toBeTruthy();
	expect(within(blocks()[5]).getByText("2.5 s")).toBeTruthy();
	view.rerender(
		<ReadingBlocks
			session={{
				...session,
				confirmed: session.confirmed.slice(0, -1),
				since: 135,
			}}
			rate={10}
			removed={{ sequence: 7, discarded: 35 }}
		/>,
	);
	expect(within(blocks()[4]).getByText("#5")).toBeTruthy();
	expect(within(blocks()[4]).getByText("1.0 s")).toBeTruthy();
	expect(view.getByText("0.0 s")).toBeTruthy();
	expect(view.getByText("−3.5 s")).toBeTruthy();
	view.unmount();
});
