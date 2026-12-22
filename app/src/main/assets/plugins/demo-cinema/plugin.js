const CATALOG_HTML = `
<!doctype html><html><body>
  <section id="catalog">
    <a class="card" href="/streams/horizon-4k.m3u8" data-id="hor-1" data-q="4K" data-fmt="m3u8" data-codec="hevc" data-hdr="HDR10" data-br="14000000">Horizon Drift</a>
    <a class="card" href="/streams/ocean-pulse-1080p.m3u8" data-id="oce-2" data-q="1080p" data-fmt="m3u8" data-codec="h264" data-br="6200000">Ocean Pulse</a>
    <a class="card" href="/streams/night-signal-1080p.mpd" data-id="nig-3" data-q="1080p" data-fmt="mpd" data-codec="av1" data-br="5400000">Night Signal</a>
    <a class="card" href="/streams/desert-echo-720p.mp4" data-id="des-4" data-q="720p" data-fmt="mp4" data-codec="h264" data-br="2800000">Desert Echo</a>
    <a class="card" href="/streams/shared-feature.m3u8" data-id="shr-5" data-q="1080p" data-fmt="m3u8" data-codec="h264" data-br="6000000">Shared Feature (Dedup Demo)</a>
  </section>
</body></html>`;

function resolveBase(context) {
  return `https://${context.store.get("mirrorHost", "cdn.demo-cinema.example")}`;
}

function queryText(arg) {
  if (typeof arg === "string") return arg.toLowerCase();
  if (arg && typeof arg === "object" && typeof arg.query === "string") {
    return arg.query.toLowerCase();
  }
  return "";
}

function readCatalog(context, q) {
  const base = resolveBase(context);
  const preferred = context.store.get("preferredQuality", "auto");
  const limit = Number(context.store.get("maxResults", 6));
  const includeLive = context.store.get("includeLive", true) === true;

  const doc = context.html.parse(CATALOG_HTML);
  const handles = context.html.select(doc, "#catalog a.card");
  const rows = context.html.extractMany(handles, ["text", "href", "data"]);

  const items = [];
  for (const row of rows) {
    const title = String(row.text || "Stream");
    if (q && !title.toLowerCase().includes(q)) continue;
    const data = row.data || {};
    const entry = {
      id: String(data.id || title.toLowerCase().replace(/\s+/g, "-")),
      title,
      type: "source",
      url: `${base}${row.href}`,
      quality: preferred === "auto" ? String(data.q || "1080p") : preferred,
      format: String(data.fmt || "m3u8"),
      source: "Demo Cinema",
      headers: { Referer: `${base}/` },
    };
    if (data.codec) entry.codec = String(data.codec);
    if (data.hdr) entry.hdr = String(data.hdr);
    if (data.br) entry.bitrate = Number(data.br);
    items.push(entry);
  }

  if (includeLive) {
    const liveTitle = "Storm News 24 (Live)";
    if (!q || liveTitle.toLowerCase().includes(q)) {
      items.push({
        id: "live-storm-24",
        title: liveTitle,
        type: "source",
        url: `${base}/live/storm-news-24.m3u8`,
        quality: preferred === "auto" ? "1080p" : preferred,
        format: "m3u8",
        isLive: true,
        source: "Demo Cinema",
        headers: { Referer: `${base}/` },
      });
    }
  }

  return items.slice(0, Math.max(1, Math.min(10, Number.isFinite(limit) ? limit : 6)));
}

export const plugin = {
  home(context) {
    return readCatalog(context, "");
  },
  search(argOrContext, maybeContext) {
    const ctx = maybeContext || argOrContext;
    const q = maybeContext ? queryText(argOrContext) : "";
    return readCatalog(ctx, q);
  },
  sources(argOrContext, maybeContext) {
    const ctx = maybeContext || argOrContext;
    const q = maybeContext ? queryText(argOrContext) : "";
    const out = readCatalog(ctx, q);
    ctx.log(`returned ${out.length} source(s)`);
    return out;
  },
  getDetails(argOrContext, maybeContext) {
    const ctx = maybeContext || argOrContext;
    const id = maybeContext && typeof argOrContext === "string" ? argOrContext : "hor-1";
    const found = readCatalog(ctx, "").find((x) => x.id === id) || readCatalog(ctx, "")[0];
    return found ? [found] : [];
  },
  getEpisodes(argOrContext, maybeContext) {
    const ctx = maybeContext || argOrContext;
    const base = resolveBase(ctx);
    return [
      { id: "ep-1", title: "Episode 1 — Cold Open", type: "episode", url: `${base}/ep/1.m3u8`, format: "m3u8", quality: "1080p" },
      { id: "ep-2", title: "Episode 2 — Signal Loss", type: "episode", url: `${base}/ep/2.m3u8`, format: "m3u8", quality: "1080p" },
    ];
  },
  test() {
    return "demo-cinema-ok";
  },
};
