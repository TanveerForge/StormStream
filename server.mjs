/**
 * StormStream — lightweight plugin host server backed by StreamPluginEngine.
 *
 * Binds to 0.0.0.0 (PORT env var, default 4173) so it works locally, in
 * containers, and inside live browser previews. Serves static UI assets from
 * `public/` and exposes a validated JSON API over `/api/*`.
 */
import { createServer } from "node:http";
import { readFile, realpath, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { loadEngine } from "./src/engine.mjs";

const MAX_BODY_BYTES = 256 * 1024;
const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ico": "image/x-icon",
};

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PUBLIC_DIR = path.resolve(__dirname, "public");

function sendJson(res, status, payload) {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
    "X-Content-Type-Options": "nosniff",
  });
  res.end(body);
}

function readJsonBody(req) {
  return new Promise((resolve, reject) => {
    let total = 0;
    const chunks = [];
    req.on("data", (chunk) => {
      total += chunk.byteLength;
      if (total > MAX_BODY_BYTES) {
        reject(Object.assign(new Error("Request body too large"), { status: 413 }));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      if (chunks.length === 0) {
        resolve({});
        return;
      }
      try {
        const parsed = JSON.parse(Buffer.concat(chunks).toString("utf8"));
        if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
          reject(Object.assign(new Error("Expected a JSON object body"), { status: 400 }));
          return;
        }
        resolve(parsed);
      } catch {
        reject(Object.assign(new Error("Invalid JSON body"), { status: 400 }));
      }
    });
    req.on("error", reject);
  });
}

function safeHeaderObject(headers) {
  if (!headers || typeof headers !== "object") return undefined;
  return headers;
}

export async function createStormStreamServer(options = {}) {
  const engine = await loadEngine();
  const {
    ENGINE_API_VERSION,
    ENGINE_NAME,
    ENGINE_VERSION,
    FileStoreBackend,
    HttpClient,
    PluginCoordinator,
    PluginManager,
    PluginRegistry,
    PluginRuntime,
    REGISTRY_COLLECTION_FORMAT,
    REGISTRY_FEED_FORMAT,
    checkSettingBounds,
    rankSources,
    resolveVisibleSettings,
    sanitizeStoreValue,
    settingsDefaults,
    validateRegistryCollection,
    validateRegistryFeed,
  } = engine;

  const pluginsDir = path.resolve(options.pluginsDir ?? path.join(__dirname, "plugins"));
  const storeDir = path.resolve(options.storeDir ?? path.join(__dirname, "data", "store"));
  const storeBackend = new FileStoreBackend({ directory: storeDir });
  const startedAt = Date.now();

  const runtime = new PluginRuntime({
    storeBackend,
    enableNativeCrypto: Boolean(options.enableNativeCrypto ?? false),
    logger: (pluginId, message) => {
      if (!options.quiet) console.log(`[plugin:${pluginId}] ${message}`);
    },
  });

  const coordinator = new PluginCoordinator(runtime, { concurrency: 4 });
  const httpClient = new HttpClient();
  const registry = new PluginRegistry({ httpClient });

  const state = {
    manager: new PluginManager(),
    loaded: new Map(), // pluginId -> LoadedPlugin
    problems: [],
  };

  async function reloadPlugins() {
    for (const prev of state.loaded.values()) {
      try {
        runtime.dispose(prev);
      } catch {
        // ignore disposal errors during reload
      }
    }
    state.loaded.clear();

    const manager = new PluginManager();
    await manager.discoverPlugins(pluginsDir);
    const problems = manager.getProblems().map((p) => ({
      pluginPath: path.basename(p.pluginPath),
      errors: p.errors ?? [],
    }));

    for (const raw of manager.listPlugins()) {
      if (!raw.manifest) continue;
      const res = await runtime.loadPlugin(raw);
      if (res.ok) {
        state.loaded.set(raw.manifest.id, res.plugin);
      } else {
        problems.push({
          pluginPath: raw.manifest.id,
          errors: [`${res.error.type}: ${res.error.message}`],
        });
      }
    }

    state.manager = manager;
    state.problems = problems;
  }

  await reloadPlugins();

  const ALLOWED_COLLECT_OPS = new Set([
    "sources",
    "search",
    "home",
    "getEpisodes",
    "getDetails",
  ]);
  const coordinators = new Map([["sources", coordinator]]);
  function getCoordinator(operation) {
    let inst = coordinators.get(operation);
    if (!inst) {
      inst = new PluginCoordinator(runtime, {
        concurrency: 4,
        sourcesCapability: operation,
      });
      coordinators.set(operation, inst);
    }
    return inst;
  }

  async function reloadSinglePlugin(pluginId) {
    const raw = state.manager.listPlugins().find((p) => p.manifest?.id === pluginId);
    if (!raw) return;
    const prev = state.loaded.get(pluginId);
    if (prev) {
      try {
        runtime.dispose(prev);
      } catch {
        // ignore disposal errors during reload
      }
    }
    const res = await runtime.loadPlugin(raw);
    if (res.ok) {
      state.loaded.set(pluginId, res.plugin);
    }
  }

  async function getPluginSettingsSnapshot(plugin) {
    const manifest = plugin.manifest;
    const defaults = settingsDefaults(manifest);
    const persisted = await storeBackend.load(manifest.id);
    const merged = { ...defaults, ...persisted };
    const visible = resolveVisibleSettings(manifest.settings, merged);
    return {
      values: merged,
      visibleKeys: visible.map((s) => s.key),
      settings: manifest.settings ?? [],
      mirrors: manifest.mirrors ?? [],
    };
  }

  async function serializePlugins() {
    const items = [];
    for (const [id, loaded] of state.loaded.entries()) {
      const m = loaded.manifest;
      const snap = await getPluginSettingsSnapshot(loaded);
      items.push({
        id,
        name: m.name,
        version: m.version,
        description: m.description ?? "",
        author: m.author ?? "",
        apiVersion: m.apiVersion ?? 1,
        capabilities: loaded.capabilities,
        domains: m.domains ?? [],
        mirrors: m.mirrors ?? [],
        settingsCount: (m.settings ?? []).length,
        settings: snap.settings,
        settingValues: snap.values,
        visibleSettingKeys: snap.visibleKeys,
      });
    }
    items.sort((a, b) => a.name.localeCompare(b.name));
    return items;
  }

  async function handleStatic(reqPath, res) {
    const realPublic = await realpath(PUBLIC_DIR);
    let decoded;
    try {
      decoded = decodeURIComponent(reqPath.split("?")[0] || "/");
    } catch {
      res.writeHead(400, { "Content-Type": "text/plain; charset=utf-8" });
      res.end("Bad Request");
      return;
    }
    if (decoded.includes("\0")) {
      res.writeHead(400, { "Content-Type": "text/plain; charset=utf-8" });
      res.end("Bad Request");
      return;
    }
    const rel = decoded === "/" ? "index.html" : decoded.replace(/^\/+/, "");
    const candidate = path.resolve(realPublic, rel);
    const prefix = realPublic.endsWith(path.sep) ? realPublic : `${realPublic}${path.sep}`;
    if (candidate !== realPublic && !candidate.startsWith(prefix)) {
      res.writeHead(403, { "Content-Type": "text/plain; charset=utf-8" });
      res.end("Forbidden");
      return;
    }
    let resolved;
    try {
      resolved = await realpath(candidate);
      if (!resolved.startsWith(prefix)) {
        res.writeHead(403, { "Content-Type": "text/plain; charset=utf-8" });
        res.end("Forbidden");
        return;
      }
      const st = await stat(resolved);
      if (!st.isFile()) {
        res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
        res.end("Not Found");
        return;
      }
      const data = await readFile(resolved);
      const ext = path.extname(resolved).toLowerCase();
      res.writeHead(200, {
        "Content-Type": MIME_TYPES[ext] ?? "application/octet-stream",
        "X-Content-Type-Options": "nosniff",
        "Cache-Control": "no-cache",
      });
      res.end(data);
    } catch {
      res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
      res.end("Not Found");
    }
  }

  const server = createServer(async (req, res) => {
    const method = req.method ?? "GET";
    const url = new URL(req.url ?? "/", "http://127.0.0.1");
    const pathname = url.pathname;

    try {
      if (pathname === "/api/health" && method === "GET") {
        sendJson(res, 200, {
          ok: true,
          app: "StormStream",
          version: "0.1.0",
          engine: {
            name: ENGINE_NAME,
            version: ENGINE_VERSION,
            apiVersion: ENGINE_API_VERSION,
          },
          pluginsLoaded: state.loaded.size,
          problems: state.problems.length,
          uptimeSec: Math.round((Date.now() - startedAt) / 1000),
        });
        return;
      }

      if (pathname === "/api/plugins" && method === "GET") {
        sendJson(res, 200, {
          plugins: await serializePlugins(),
          problems: state.problems,
        });
        return;
      }

      if (pathname === "/api/plugins/reload" && method === "POST") {
        await reloadPlugins();
        sendJson(res, 200, {
          ok: true,
          plugins: await serializePlugins(),
          problems: state.problems,
        });
        return;
      }

      if (pathname === "/api/collect" && method === "POST") {
        const body = await readJsonBody(req);
        const query = typeof body.query === "string" ? body.query.trim() : "";
        const operation = typeof body.operation === "string" ? body.operation : "sources";
        if (!ALLOWED_COLLECT_OPS.has(operation)) {
          sendJson(res, 400, {
            ok: false,
            error: `Unsupported collect operation '${operation}'`,
          });
          return;
        }
        const requestedIds = Array.isArray(body.pluginIds)
          ? body.pluginIds.filter((x) => typeof x === "string")
          : null;

        const targets = [];
        for (const [id, loaded] of state.loaded.entries()) {
          if (requestedIds && !requestedIds.includes(id)) continue;
          if (!loaded.capabilities.includes(operation)) continue;
          targets.push(loaded);
        }

        if (targets.length === 0) {
          sendJson(res, 200, {
            results: [],
            outcomes: [],
            stats: {
              pluginsRun: 0,
              pluginsSucceeded: 0,
              pluginsFailed: 0,
              totalResults: 0,
              duplicatesRemoved: 0,
            },
          });
          return;
        }

        const args = query ? [{ query }] : [];
        const collected = await getCoordinator(operation).collectSources(targets, args);
        const ranked = rankSources(collected.results);
        sendJson(res, 200, {
          results: ranked.map((r) => ({
            ...r,
            headers: safeHeaderObject(r.headers),
          })),
          outcomes: collected.outcomes,
          stats: collected.stats,
        });
        return;
      }

      const runMatch = /^\/api\/plugins\/([^/]+)\/run$/.exec(pathname);
      if (runMatch && method === "POST") {
        const pluginId = decodeURIComponent(runMatch[1]);
        const loaded = state.loaded.get(pluginId);
        if (!loaded) {
          sendJson(res, 404, { ok: false, error: `Plugin '${pluginId}' not found` });
          return;
        }
        const body = await readJsonBody(req);
        const operation = typeof body.operation === "string" ? body.operation : "";
        if (!operation || !loaded.capabilities.includes(operation)) {
          sendJson(res, 400, {
            ok: false,
            error: `Capability '${operation}' not exposed by '${pluginId}'`,
            capabilities: loaded.capabilities,
          });
          return;
        }
        const args = Array.isArray(body.args) ? body.args : [];
        const result = await runtime.execute(loaded, operation, args, {
          trace: Boolean(body.trace ?? true),
        });
        sendJson(res, result.success ? 200 : 422, result);
        return;
      }

      const settingsMatch = /^\/api\/plugins\/([^/]+)\/settings$/.exec(pathname);
      if (settingsMatch) {
        const pluginId = decodeURIComponent(settingsMatch[1]);
        const loaded = state.loaded.get(pluginId);
        if (!loaded) {
          sendJson(res, 404, { ok: false, error: `Plugin '${pluginId}' not found` });
          return;
        }
        if (method === "GET") {
          sendJson(res, 200, { ok: true, ...(await getPluginSettingsSnapshot(loaded)) });
          return;
        }
        if (method === "POST") {
          const body = await readJsonBody(req);
          const incoming =
            body.values && typeof body.values === "object" && !Array.isArray(body.values)
              ? body.values
              : {};
          const declared = new Map((loaded.manifest.settings ?? []).map((s) => [s.key, s]));
          const current = await storeBackend.load(pluginId);
          const next = { ...current };
          const errors = [];

          for (const [key, rawValue] of Object.entries(incoming)) {
            const spec = declared.get(key);
            if (!spec) {
              errors.push(`Unknown setting '${key}'`);
              continue;
            }
            const clean = sanitizeStoreValue(rawValue);
            if (!clean.ok) {
              errors.push(`${key}: ${clean.error.message}`);
              continue;
            }
            const val = clean.value;
            if (spec.type === "boolean" && typeof val !== "boolean") {
              errors.push(`Setting '${key}' must be a boolean`);
              continue;
            }
            if (spec.type === "number" && (typeof val !== "number" || !Number.isFinite(val))) {
              errors.push(`Setting '${key}' must be a finite number`);
              continue;
            }
            if (spec.type === "string" && typeof val !== "string") {
              errors.push(`Setting '${key}' must be a string`);
              continue;
            }
            if (spec.type === "select") {
              if (typeof val !== "string" || !(spec.options ?? []).includes(val)) {
                errors.push(`Setting '${key}' must be one of ${(spec.options ?? []).join(", ")}`);
                continue;
              }
            }
            if (spec.type === "mirror") {
              const mirrors = loaded.manifest.mirrors ?? [];
              if (typeof val !== "string" || !mirrors.includes(val)) {
                errors.push(`Setting '${key}' must be a declared mirror (${mirrors.join(", ")})`);
                continue;
              }
            }
            const boundsErr = checkSettingBounds(spec, val);
            if (boundsErr) {
              errors.push(boundsErr);
              continue;
            }
            next[key] = val;
          }

          if (errors.length > 0) {
            sendJson(res, 400, { ok: false, errors });
            return;
          }

          await storeBackend.save(pluginId, next);
          await reloadSinglePlugin(pluginId);
          const refreshed = state.loaded.get(pluginId) ?? loaded;
          sendJson(res, 200, { ok: true, ...(await getPluginSettingsSnapshot(refreshed)) });
          return;
        }
      }

      if (pathname === "/api/registry/inspect" && method === "POST") {
        const body = await readJsonBody(req);
        let parsed = body.payload;
        if (parsed === undefined && typeof body.url === "string" && body.url.trim().length > 0) {
          const targetUrl = body.url.trim();
          let resp;
          try {
            resp = await httpClient.get(targetUrl, { timeoutMs: 8000 });
          } catch (err) {
            sendJson(res, 400, {
              ok: false,
              error: err instanceof Error ? err.message : "Failed to fetch URL",
            });
            return;
          }
          if (resp.status < 200 || resp.status >= 300) {
            sendJson(res, 400, { ok: false, error: `HTTP ${resp.status} fetching feed` });
            return;
          }
          try {
            parsed = JSON.parse(resp.body);
          } catch {
            sendJson(res, 400, { ok: false, error: "Remote URL did not return valid JSON" });
            return;
          }
        }
        if (parsed === undefined) {
          sendJson(res, 400, { ok: false, error: "Provide either 'url' or JSON 'payload'" });
          return;
        }

        const fmt =
          parsed && typeof parsed === "object" && "format" in parsed ? parsed.format : undefined;
        const installed = [...state.loaded.values()].map((p) => ({
          id: p.manifest.id,
          version: p.manifest.version,
        }));

        if (fmt === REGISTRY_COLLECTION_FORMAT) {
          const check = validateRegistryCollection(parsed);
          if (!check.ok) {
            sendJson(res, 400, { ok: false, errors: check.errors });
            return;
          }
          sendJson(res, 200, {
            ok: true,
            kind: "collection",
            name: check.collection.name ?? "Collection",
            repositories: check.collection.repositories,
          });
          return;
        }

        if (fmt === REGISTRY_FEED_FORMAT) {
          const check = validateRegistryFeed(parsed);
          if (!check.ok) {
            sendJson(res, 400, { ok: false, errors: check.errors });
            return;
          }
          const installedMap = new Map(installed.map((p) => [p.id, p.version]));
          sendJson(res, 200, {
            ok: true,
            kind: "feed",
            name: check.feed.name ?? "Plugin Feed",
            plugins: check.feed.plugins.map((p) => ({
              id: p.id,
              name: p.name,
              version: p.version,
              apiVersion: p.apiVersion,
              installedVersion: installedMap.get(p.id) ?? null,
              hasManifestSha256: Boolean(p.manifestSha256),
              filesCount: (p.files ?? []).length,
              url: p.url,
            })),
          });
          return;
        }

        sendJson(res, 400, {
          ok: false,
          error: `Unrecognized format '${String(fmt)}' (expected registry or collection manifest)`,
        });
        return;
      }

      if (pathname.startsWith("/api/")) {
        sendJson(res, 404, { ok: false, error: `No route for ${method} ${pathname}` });
        return;
      }

      if (method !== "GET" && method !== "HEAD") {
        res.writeHead(405, { "Content-Type": "text/plain; charset=utf-8" });
        res.end("Method Not Allowed");
        return;
      }
      await handleStatic(pathname, res);
    } catch (err) {
      const status = err && typeof err === "object" && "status" in err ? err.status : 500;
      sendJson(res, status, {
        ok: false,
        error: status >= 500 ? "Internal server error" : err.message,
      });
    }
  });

  return {
    server,
    engine,
    close: async () => {
      for (const loaded of state.loaded.values()) {
        try {
          runtime.dispose(loaded);
        } catch {
          // ignore
        }
      }
      runtime.shutdown();
      httpClient.destroy();
      registry.destroy();
      await new Promise((resolve) => server.close(resolve));
    },
  };
}

// Run standalone when executed directly (`node server.mjs`)
const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const port = Number(process.env.PORT ?? 4173);
  const host = process.env.HOST ?? "0.0.0.0";
  const app = await createStormStreamServer();
  app.server.listen(port, host, () => {
    console.log(`StormStream listening on http://${host}:${port}`);
  });
  const stop = async () => {
    await app.close();
    process.exit(0);
  };
  process.on("SIGINT", () => void stop());
  process.on("SIGTERM", () => void stop());
}
