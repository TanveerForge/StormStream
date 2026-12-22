/**
 * Locates and dynamically imports StreamPluginEngine from:
 *  1. `SPE_ENGINE_PATH` environment variable (file path to `dist/src/index.js`)
 *  2. Installed npm package `stream-plugin-engine`
 *  3. Sibling repo checkout `../StreamPluginEngine/dist/src/index.js`
 */
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..");

export async function loadEngine() {
  const candidates = [];
  if (process.env.SPE_ENGINE_PATH) {
    candidates.push(path.resolve(process.env.SPE_ENGINE_PATH));
  }
  const sibling = path.resolve(repoRoot, "..", "StreamPluginEngine", "dist", "src", "index.js");
  candidates.push(sibling);

  for (const file of candidates) {
    if (existsSync(file)) {
      return await import(pathToFileURL(file).href);
    }
  }

  try {
    return await import("stream-plugin-engine");
  } catch (err) {
    throw new Error(
      [
        "Could not locate StreamPluginEngine.",
        "Build it next to this repo (`git clone https://github.com/TanveerForge/StreamPluginEngine.git && cd StreamPluginEngine && npm ci && npm run build`),",
        "install `stream-plugin-engine`, or set SPE_ENGINE_PATH=/path/to/dist/src/index.js.",
        `Original error: ${err instanceof Error ? err.message : String(err)}`,
      ].join(" "),
    );
  }
}
