import { resolve } from "node:path";
import { run } from "@tauri-apps/cli";

// Tauri renames Cargo's main executable after building. Keep both applications
// usable even if the other one is already open or was built from the same tree.
process.env.CARGO_TARGET_DIR = resolve(process.env.CARGO_TARGET_DIR ?? "src-tauri/target", "programmer");
const command = process.argv[2];
if (command !== "dev" && command !== "build") throw new Error("请选择 dev 或 build");
const args = [command, "--config", "src-tauri/tauri.programmer.conf.json"];
if (command === "build") args.push("--no-bundle", "--", "--locked");
await run(args);
