// Package an existing x64 build. Keep signing and updater artifacts separate.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

if (process.platform !== "win32" || process.arch !== "x64" || process.argv.length !== 3) {
  throw new Error("Usage on x64 Windows: npm run bundle:windows -- <release-directory>");
}

const settings = dirname(dirname(fileURLToPath(import.meta.url)));
const input = realpathSync(process.argv[2]);
const target = process.env.CARGO_TARGET_DIR
  ? resolve(process.env.CARGO_TARGET_DIR)
  : mkdtempSync(join(tmpdir(), "mac-flavor-windows-"));
const output = join(target, "release");
const sidecars = join(output, "sidecars");
mkdirSync(sidecars, { recursive: true });
const main = "mac-flavor-windows-settings.exe";
const dock = "mac-flavor-windows";
const hook = "mac_flavor_windows_hook.dll";
if (input.toLowerCase() !== realpathSync(output).toLowerCase()) {
  copyFileSync(join(input, main), join(output, main));
}
copyFileSync(join(input, dock + ".exe"), join(sidecars, dock + "-x86_64-pc-windows-msvc.exe"));
copyFileSync(join(input, hook), join(sidecars, hook));

const config = JSON.parse(readFileSync(join(settings, "src-tauri", "tauri.bundle.conf.json"), "utf8"));
config.bundle.externalBin = [join(sidecars, dock)];
config.bundle.resources = { [join(sidecars, hook)]: hook };
config.bundle.createUpdaterArtifacts = false;
const cli = join(settings, "node_modules", "@tauri-apps", "cli", "tauri.js");
const result = spawnSync(process.execPath, [
  cli, "bundle", "--bundles", "nsis", "--config", JSON.stringify(config),
], { cwd: settings, stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: target } });
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
