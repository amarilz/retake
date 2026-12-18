import { execFileSync } from "node:child_process";
import {
	copyFileSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { expect, it } from "vitest";

it("syncs only project versions and rejects malformed releases", () => {
	const cwd = mkdtempSync(join(tmpdir(), "retake-version-"));
	const run = () =>
		execFileSync(process.execPath, [resolve("scripts/sync-version.mjs")], {
			cwd,
			stdio: "pipe",
		});
	const files = [
		"Cargo.toml",
		"Cargo.lock",
		"package.json",
		"package-lock.json",
	];
	try {
		for (const file of files) copyFileSync(file, join(cwd, file));
		const version = join(cwd, "VERSION");
		writeFileSync(version, "12.34.56\n");
		run();
		const read = (file) => readFileSync(join(cwd, file), "utf8");
		expect(JSON.parse(read("package.json")).version).toBe("12.34.56");
		expect(JSON.parse(read("package-lock.json")).packages[""].version).toBe(
			"12.34.56",
		);
		expect(read("Cargo.toml")).toContain('version = "12.34.56"');
		expect(read("Cargo.lock").match(/version = "12\.34\.56"/g)).toHaveLength(2);
		const before = files.map(read);
		writeFileSync(version, "invalid");
		expect(run).toThrow();
		expect(files.map(read)).toEqual(before);
	} finally {
		rmSync(cwd, { recursive: true, force: true });
	}
});
