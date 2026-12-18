import { Check } from "lucide-react";
import { blockTime, type Timeline } from "../shared/timeline";

export function ReadingBlocks({
	session,
	rate,
	removed,
}: {
	session: Timeline;
	rate: number;
	removed?: { sequence: number; discarded: number };
}) {
	const recent = session.confirmed.slice(-4);
	const earlier = session.confirmed.length - recent.length;
	return (
		<ol className="reading-blocks" aria-label="Recent reading blocks">
			{earlier > 0 && <li className="earlier-blocks">+{earlier} earlier</li>}
			{recent.map(({ start, end }, i) => (
				<li key={start} className="saved-block">
					<span>
						<Check size={13} aria-hidden="true" />#{earlier + i + 1}
					</span>
					<strong>{blockTime(end - start, rate)}</strong>
				</li>
			))}
			<li className="current-block">
				<span>Current</span>
				<strong>{blockTime(session.total - session.since, rate)}</strong>
				{removed && removed.discarded > 0 && (
					<span
						key={removed.sequence}
						className="removed-block"
						aria-hidden="true"
					>
						−{blockTime(removed.discarded, rate)}
					</span>
				)}
			</li>
		</ol>
	);
}
