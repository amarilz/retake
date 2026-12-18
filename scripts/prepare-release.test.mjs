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

it("prepares first and incremental releases, skips duplicates and protects existing tags", () => {
	const cwd = mkdtempSync(join(tmpdir(), "retake-release-"));
	const git = (...args) =>
		execFileSync(
			"git",
			[
				"-c",
				"user.name=Test",
				"-c",
				"user.email=test@example.com",
				"-c",
				"commit.gpgSign=false",
				"-c",
				"tag.gpgSign=false",
				...args,
			],
			{ cwd, stdio: "pipe" },
		);
	const prepare = (input = "") =>
		execFileSync(process.execPath, [resolve("scripts/prepare-release.mjs")], {
			cwd,
			input,
			encoding: "utf8",
			stdio: "pipe",
			env: { ...process.env, GITHUB_REPOSITORY: "example/retake" },
		});
	const notes = () => readFileSync(join(cwd, "release-notes.md"), "utf8");
	try {
		for (const file of [
			"Cargo.toml",
			"Cargo.lock",
			"package.json",
			"package-lock.json",
		])
			copyFileSync(file, join(cwd, file));
		writeFileSync(join(cwd, "VERSION"), "1.0.0");
		git("init");
		git("commit", "--allow-empty", "-m", "feat(audio): add recording");
		expect(prepare()).toContain("tag=v1.0.0\npublish=true");
		expect(notes()).toContain("drag **Retake** into **Applications**");
		expect(notes()).toContain("**System Settings → Privacy & Security**");
		expect(notes()).toContain("**Open Anyway**");
		expect(notes()).not.toContain("## Run locally");
		expect(notes()).toContain("## Features\n\n- add recording");
		expect(notes()).not.toContain("compare/");
		git("tag", "v1.0.0");
		expect(prepare("v1.0.0\n").trim()).toBe("publish=false");
		git("commit", "--allow-empty", "-m", "fix(ui)!: change shortcuts");
		expect(prepare).toThrow(/different commit/);
		writeFileSync(join(cwd, "VERSION"), "1.0.1");
		expect(prepare("v1.0.0\n")).toContain("tag=v1.0.1");
		expect(notes()).toContain("## Install on macOS");
		expect(notes()).toContain("**Breaking change** change shortcuts");
		expect(notes()).not.toContain("add recording");
		expect(notes()).toContain("example/retake/compare/v1.0.0...v1.0.1");
	} finally {
		rmSync(cwd, { recursive: true, force: true });
	}
});
