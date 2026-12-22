# StormStream

A lightweight, zero-dependency streaming plugin hub built on top of [`StreamPluginEngine`](https://github.com/TanveerForge/StreamPluginEngine).

StormStream discovers local sandboxed plugins from `./plugins`, runs them concurrently with deduplication and ranking, renders manifest-driven settings (including `mirrors`, numeric bounds, groups, and `visibleWhen` conditionals), validates remote registry feeds and collections, and persists plugin settings atomically via `FileStoreBackend`.

## Features

- **Discover & Sources** — search or browse streams across all installed plugins at once with per-plugin filter chips, live deduplication stats, quality/format/HDR badges, URL copy, and JSON inspection.
- **Plugins** — inspect discovered plugins, API version, declared capabilities, allowed domains, discovery problems, and run one-click health checks with optional trace output.
- **Settings** — auto-generated forms from each plugin's `manifest.json` supporting `boolean`, `string`, `number` (with `min`/`max`/`step`), `select`, `mirror`, `group`, `placeholder`, and `visibleWhen`, persisted atomically under `./data/store`.
- **Repositories** — inspect remote `registry.json` feeds or paste `stream-plugin-engine-collection` / feed JSON for offline validation with SSRF checks.
- **Offline-ready UI** — dark streaming interface using pure HTML/CSS/JS with zero external CDN dependencies and safe DOM rendering.

## Project Structure

```
StormStream/
├── server.mjs               # HTTP API + static server (0.0.0.0:4173)
├── src/
│   └── engine.mjs           # Dynamic loader for StreamPluginEngine
├── public/
│   ├── index.html           # 4-tab UI shell
│   ├── styles.css           # Dark theme styling
│   └── app.js               # Client state, rendering, API calls
├── plugins/
│   ├── demo-cinema/         # Single-file offline API v2 demo plugin
│   └── demo-docs/           # Multi-file offline API v2 demo plugin
├── tests/
│   └── server.test.mjs      # Integration tests (node:test)
└── .github/workflows/
    └── ci.yml               # Node 20/22/24 CI workflow
```

## Quick Start

### Prerequisites

- Node.js `>= 20.19.0`
- A built copy of `StreamPluginEngine` (either as a sibling folder `../StreamPluginEngine`, installed as `stream-plugin-engine`, or pointed to via `SPE_ENGINE_PATH`).

```bash
# Build StreamPluginEngine alongside StormStream
git clone -b perf/faster-engine https://github.com/TanveerForge/StreamPluginEngine.git
cd StreamPluginEngine && npm ci && npm run build && cd ..

# Run StormStream
cd StormStream
npm start
```

Open `http://localhost:4173` in your browser.

### Environment Variables

| Variable | Default | Description |
| --- | --- | --- |
| `PORT` | `4173` | Listening port |
| `HOST` | `0.0.0.0` | Bind interface |
| `SPE_ENGINE_PATH` | `../StreamPluginEngine/dist/src/index.js` | Path to built `StreamPluginEngine` ESM entrypoint |
| `STORMSTREAM_PLUGINS_DIR` | `./plugins` | Directory scanned for plugins |
| `STORMSTREAM_DATA_DIR` | `./data` | Storage root for `FileStoreBackend` |

## API Endpoints

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/health` | Server health, loaded plugin count, engine metadata |
| `GET` | `/api/plugins` | Discovered plugins, manifest settings, values, and problems |
| `POST` | `/api/plugins/reload` | Re-scan `./plugins` and rebuild the coordinator |
| `POST` | `/api/collect` | Run `sources`, `search`, `home`, `getEpisodes`, or `getDetails` across plugins with dedup & ranking |
| `POST` | `/api/plugins/:id/run` | Invoke a single plugin capability (optionally with `trace: true`) |
| `GET` | `/api/plugins/:id/settings` | Read current & visible settings for a plugin |
| `POST` | `/api/plugins/:id/settings` | Validate bounds & persist settings atomically |
| `POST` | `/api/registry/inspect` | Validate a remote feed URL (SSRF-checked) or offline JSON payload |

## Running Tests

```bash
npm test
```

## Scope & License

StormStream uses offline sample plugins and intentionally excludes DRM bypass, anti-bot/CAPTCHA evasion, browser automation, and site-specific scrapers.

MIT © 2026 TanveerForge / StormStream contributors
