#!/usr/bin/env node
// Builds the static frontend bundle embedded in the Tauri desktop app.
//
// Clears web-only public env vars so no API base/token/default repo is baked
// into the bundle, then runs `next build` with static export enabled.
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const nextBin = require.resolve("next/dist/bin/next");

const env = { ...process.env, CARTOGRAPHER_DESKTOP: "1" };
delete env.NEXT_PUBLIC_API_BASE;
delete env.NEXT_PUBLIC_API_TOKEN;
delete env.NEXT_PUBLIC_DEFAULT_REPO;

const result = spawnSync(process.execPath, [nextBin, "build"], {
  stdio: "inherit",
  env,
});

if (result.error) {
  console.error(result.error);
  process.exit(1);
}
process.exit(result.status ?? 1);
