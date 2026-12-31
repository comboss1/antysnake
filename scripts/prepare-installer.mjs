// Render the vendored NSIS template with build-specific values before `tauri build`.
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const config = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const version = String(config.version);
const template = readFileSync(join(root, "src-tauri", "windows", "template.nsi"), "utf8");
const pluginPath = join(process.env.LOCALAPPDATA || process.env.USERPROFILE || "", "tauri", "NSIS", "Plugins", "x86-unicode", "additional");
const engineStage = join(root, "src-tauri", "windows", "engine-stage.nsh");
let rendered = template
  .replaceAll("__VERSION__", version)
  .replaceAll("__PLUGINSPATH__", pluginPath)
  .replaceAll("__ENGINE_STAGE_NSH__", engineStage);
if (process.argv.includes("--addon")) rendered = rendered.replace('Section /o "Camoufox"', 'Section "Camoufox"');
writeFileSync(join(root, "src-tauri", "windows", "rendered-installer.nsi"), rendered);
console.log(`rendered installer template for ${version}`);
