// Build one offline engine pack per Windows recipe. Run in the release workflow.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { join, resolve } from "node:path";

const root = process.cwd();
const stageMode = process.argv.find((arg) => arg.startsWith("--stage="))?.split("=")[1];
const manifest = JSON.parse(readFileSync(join(root, "src-tauri", "engines.json"), "utf8"));
const outDir = join(root, "packs");
const staging = stageMode ? join(root, "src-tauri", "engine-stage") : join(root, ".engine-pack-staging");
mkdirSync(outDir, { recursive: true });
if (!stageMode || stageMode === "lite" || stageMode === "addon") { rmSync(staging, { recursive: true, force: true }); }
mkdirSync(staging, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const retryable = (status) => status === 403 || status === 408 || status === 429 || status >= 500;

async function fetchVerified(url, dest, sha, bytes) {
  if (existsSync(dest) && (await sha256File(dest)) === sha.toLowerCase()) { console.log("  cached"); return; }
  for (let attempt = 0; attempt < 3; attempt++) {
    const part = `${dest}.part`;
    rmSync(part, { force: true });
    try {
      const response = await fetch(url, { redirect: "follow" });
      if (!response.ok) {
        if (retryable(response.status) && attempt < 2) {
          const retryAfter = Number(response.headers.get("retry-after")) || 0;
          await sleep(retryAfter ? retryAfter * 1000 : [1000, 3000, 7000][attempt]);
          continue;
        }
        throw new Error(`HTTP ${response.status}`);
      }
      const total = Number(response.headers.get("content-length")) || bytes;
      const hash = createHash("sha256");
      const out = createWriteStream(part);
      let got = 0;
      for await (const chunk of response.body) {
        hash.update(chunk);
        got += chunk.length;
        if (!out.write(chunk)) await new Promise((r) => out.once("drain", r));
        if (got % (64 * 1024 * 1024) < chunk.length) process.stdout.write(`  ${Math.round((got / total) * 100)}%\r`);
      }
      await new Promise((r, j) => out.end((e) => (e ? j(e) : r())));
      const digest = hash.digest("hex");
      if (digest !== sha.toLowerCase()) throw new Error(`sha256 mismatch: ${digest}`);
      rmSync(dest, { force: true });
      await import("node:fs/promises").then((fs) => fs.rename(part, dest));
      return;
    } catch (error) {
      rmSync(part, { force: true });
      if (attempt >= 2) throw error;
      await sleep([1000, 3000][attempt]);
    }
  }
}

async function sha256File(path) {
  return new Promise((resolveHash, reject) => {
    const hash = createHash("sha256");
    createReadStream(path).on("data", (chunk) => hash.update(chunk)).on("end", () => resolveHash(hash.digest("hex"))).on("error", reject);
  });
}

const stageKeep = [];
for (const [engine, entry] of Object.entries(manifest.engines)) {
  if (process.env.ENGINE_PACK_ONLY && !process.env.ENGINE_PACK_ONLY.split(",").includes(engine)) continue;
  const recipe = entry.platforms?.windows;
  if (!recipe) continue;
  if (stageMode === "lite" && engine === "camoufox") { stageKeep.push([engine, recipe, null]); continue; }
  if (stageMode === "addon" && engine !== "camoufox") { stageKeep.push([engine, recipe, null]); continue; }
  const dir = join(staging, engine, recipe.version);
  mkdirSync(dir, { recursive: true });
  const dest = join(dir, recipe.archive);
  console.log(`[${engine}] ${recipe.version}`);
  const packZip = join(outDir, `engine-${engine}-${recipe.version}.zip`);
  if (stageMode && existsSync(packZip)) {
    const extract = spawnSync("tar.exe", ["-x", "-f", resolve(packZip), "-C", staging], { stdio: "inherit" });
    if (extract.status === 0 && existsSync(dest) && (await sha256File(dest)) === recipe.sha256.toLowerCase()) {
      console.log("  from pack cache");
      stageKeep.push([engine, recipe, dest]);
      continue;
    }
  }
  let lastError;
  for (const url of recipe.urls) {
    try {
      await fetchVerified(url, dest, recipe.sha256, recipe.bytes);
      lastError = null;
      break;
    } catch (error) {
      lastError = error;
      console.log(`  ${url} -> ${error.message}`);
    }
  }
  if (lastError || !existsSync(dest)) throw new Error(`${engine}: ${lastError?.message ?? "download failed"}`);
  const digest = await sha256File(dest);
  if (digest !== recipe.sha256.toLowerCase()) throw new Error(`${engine}: final hash mismatch`);
  if (stageMode) {
    stageKeep.push([engine, recipe, dest]);
    continue;
  }
  const zip = join(outDir, `engine-${engine}-${recipe.version}.zip`);
  const rel = `${engine}/${recipe.version}/${recipe.archive}`;
  const tar = spawnSync("tar.exe", ["-a", "-c", "-f", resolve(zip), "-C", staging, rel], { stdio: "inherit" });
  if (tar.status !== 0) throw new Error(`${engine}: zip failed`);
  console.log(`[${engine}] wrote ${zip}`);
}

if (stageMode) {
  if (!["lite", "full", "addon"].includes(stageMode)) throw new Error("use --stage=lite, --stage=full or --stage=addon");
  const lines = [`; generated by engine-pack.mjs`, `!define ENGINE_FULL ${stageMode === "full" ? 1 : 0}`];
  for (const [engine, recipe, dest] of stageKeep) {
    lines.push(`!macro ENGINE_FILES_${engine.toUpperCase()}`);
    if (dest) lines.push(`  File "/oname=${recipe.archive}" "${resolve(dest)}"`);
    lines.push(`!macroend`);
  }
  mkdirSync(join(root, "src-tauri", "windows"), { recursive: true });
  writeFileSync(join(root, "src-tauri", "windows", "engine-stage.nsh"), lines.join("\n") + "\n");
  console.log(`staged ${stageKeep.filter(([, , dest]) => dest).length} engine archive(s) for ${stageMode}`);
} else {
  rmSync(staging, { recursive: true, force: true });
}
