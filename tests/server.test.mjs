import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, describe, it } from "node:test";
import { createStormStreamServer } from "../server.mjs";

let app;
let baseUrl;
let tempStoreDir;

before(async () => {
  tempStoreDir = mkdtempSync(path.join(tmpdir(), "stormstream-test-"));
  app = await createStormStreamServer({
    storeDir: tempStoreDir,
    pluginsDir: path.resolve("plugins"),
    quiet: true,
  });
  await new Promise((resolve) => app.server.listen(0, "127.0.0.1", resolve));
  const addr = app.server.address();
  baseUrl = `http://127.0.0.1:${addr.port}`;
});

after(async () => {
  await app.close();
  rmSync(tempStoreDir, { recursive: true, force: true });
});

async function req(urlPath, options = {}) {
  const res = await fetch(`${baseUrl}${urlPath}`, {
    headers: { "Content-Type": "application/json" },
    ...options,
  });
  const text = await res.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    // non-JSON response (e.g. HTML)
  }
  return { status: res.status, headers: res.headers, text, json };
}

describe("StormStream server", () => {
  it("serves static HTML shell with relative asset links", async () => {
    const res = await req("/");
    assert.equal(res.status, 200);
    assert.match(res.headers.get("content-type") ?? "", /text\/html/);
    assert.match(res.text, /StormStream/);
    assert.doesNotMatch(res.text, /https?:\/\/cdn\./i);
  });

  it("blocks path traversal on static files", async () => {
    const res = await req("/../package.json");
    assert.ok(res.status === 403 || res.status === 404);
  });

  it("reports engine metadata on /api/health", async () => {
    const res = await req("/api/health");
    assert.equal(res.status, 200);
    assert.equal(res.json.ok, true);
    assert.equal(res.json.pluginsLoaded, 2);
    assert.ok(res.json.engine.version);
    assert.equal(res.json.engine.apiVersion, 2);
  });

  it("discovers both demo plugins cleanly with zero problems", async () => {
    const res = await req("/api/plugins");
    assert.equal(res.status, 200);
    assert.equal(res.json.problems.length, 0);
    const ids = res.json.plugins.map((p) => p.id).sort();
    assert.deepEqual(ids, ["demo.cinema", "demo.docs"]);
    const cinema = res.json.plugins.find((p) => p.id === "demo.cinema");
    assert.ok(cinema.mirrors.length >= 2);
    assert.ok(cinema.settings.length >= 4);
    assert.equal(cinema.settingValues.mirrorHost, "cdn.demo-cinema.example");
    assert.equal(cinema.settingValues.preferredQuality, "auto");
  });

  it("collects and deduplicates shared streams across plugins", async () => {
    const res = await req("/api/collect", {
      method: "POST",
      body: JSON.stringify({ query: "", operation: "sources" }),
    });
    assert.equal(res.status, 200);
    assert.equal(res.json.stats.pluginsRun, 2);
    assert.equal(res.json.stats.pluginsFailed, 0);
    assert.ok(res.json.stats.duplicatesRemoved >= 1);
    const sharedCount = res.json.results.filter((r) =>
      r.url.includes("shared-feature.m3u8"),
    ).length;
    assert.equal(sharedCount, 1);
  });

  it("filters collect results by search query and rejects unsupported operations", async () => {
    const res = await req("/api/collect", {
      method: "POST",
      body: JSON.stringify({ query: "Horizon", operation: "sources" }),
    });
    assert.equal(res.status, 200);
    assert.ok(res.json.results.length >= 1);
    assert.ok(
      res.json.results.every((r) => r.title.toLowerCase().includes("horizon")),
    );

    const badOp = await req("/api/collect", {
      method: "POST",
      body: JSON.stringify({ query: "", operation: "test" }),
    });
    assert.equal(badOp.status, 400);
  });

  it("runs single-plugin health check and details", async () => {
    const res = await req("/api/plugins/demo.cinema/run", {
      method: "POST",
      body: JSON.stringify({ operation: "test", trace: true }),
    });
    assert.equal(res.status, 200);
    assert.equal(res.json.success, true);
    assert.equal(res.json.value, "demo-cinema-ok");
    assert.ok(res.json.trace);

    const details = await req("/api/plugins/demo.cinema/run", {
      method: "POST",
      body: JSON.stringify({ operation: "getDetails", args: ["hor-1"] }),
    });
    assert.equal(details.status, 200);
    assert.equal(details.json.success, true);
    assert.equal(details.json.value[0].id, "hor-1");
  });

  it("validates settings bounds, persists updates, and reloads live plugin state", async () => {
    const bad = await req("/api/plugins/demo.cinema/settings", {
      method: "POST",
      body: JSON.stringify({ values: { maxResults: 9999 } }),
    });
    assert.equal(bad.status, 400);
    assert.ok(Array.isArray(bad.json.errors));

    const badMirror = await req("/api/plugins/demo.cinema/settings", {
      method: "POST",
      body: JSON.stringify({ values: { mirrorHost: "evil.example.com" } }),
    });
    assert.equal(badMirror.status, 400);

    const good = await req("/api/plugins/demo.cinema/settings", {
      method: "POST",
      body: JSON.stringify({
        values: {
          mirrorHost: "mirror.demo-cinema.net",
          includeLive: false,
          maxResults: 2,
        },
      }),
    });
    assert.equal(good.status, 200);
    assert.equal(good.json.values.mirrorHost, "mirror.demo-cinema.net");
    assert.equal(good.json.values.preferredQuality, "auto");
    assert.equal(good.json.values.includeLive, false);
    assert.equal(good.json.values.maxResults, 2);
    // visibleWhen hides maxResults when includeLive === false
    assert.equal(good.json.visibleKeys.includes("maxResults"), false);

    // Live plugin run immediately picks up updated mirrorHost and maxResults
    const run = await req("/api/plugins/demo.cinema/run", {
      method: "POST",
      body: JSON.stringify({ operation: "sources", args: [] }),
    });
    assert.equal(run.status, 200);
    assert.equal(run.json.value.length, 2);
    assert.ok(run.json.value.every((r) => r.url.startsWith("https://mirror.demo-cinema.net/")));
  });

  it("validates offline collection manifests and rejects SSRF URLs", async () => {
    const ok = await req("/api/registry/inspect", {
      method: "POST",
      body: JSON.stringify({
        payload: {
          format: "stream-plugin-engine-collection",
          version: 1,
          name: "Test Hub",
          repositories: ["https://plugins.example.com/registry.json"],
        },
      }),
    });
    assert.equal(ok.status, 200);
    assert.equal(ok.json.kind, "collection");
    assert.equal(ok.json.repositories.length, 1);

    const ssrf = await req("/api/registry/inspect", {
      method: "POST",
      body: JSON.stringify({ url: "http://127.0.0.1:9999/registry.json" }),
    });
    assert.equal(ssrf.status, 400);
  });
});
