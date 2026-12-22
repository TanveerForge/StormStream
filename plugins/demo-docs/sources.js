export function getSources(argOrContext, maybeContext) {
  const ctx = maybeContext || argOrContext;
  const qRaw =
    maybeContext && argOrContext
      ? typeof argOrContext === "string"
        ? argOrContext
        : argOrContext.query || ""
      : "";
  const q = String(qRaw).toLowerCase();
  const includeArchives = ctx.store.get("includeArchives", true) === true;

  const catalog = [
    {
      id: "doc-deep-space",
      title: "Deep Space Archive",
      type: "source",
      url: "https://docs.example.net/streams/deep-space-4k.m3u8",
      quality: "4K",
      format: "m3u8",
      codec: "hevc",
      bitrate: 16000000,
      source: "Demo Docs",
      isDownload: true,
    },
    {
      id: "doc-alpine",
      title: "Alpine Timelapse",
      type: "source",
      url: "https://docs.example.net/streams/alpine-1080p.mp4",
      quality: "1080p",
      format: "mp4",
      codec: "h264",
      bitrate: 5000000,
      source: "Demo Docs",
    },
    {
      id: "doc-shared",
      title: "Shared Feature (Dedup Demo)",
      type: "source",
      url: "https://cdn.demo-cinema.example/streams/shared-feature.m3u8",
      quality: "1080p",
      format: "m3u8",
      codec: "h264",
      bitrate: 6000000,
      source: "Demo Docs",
    },
  ];

  const filtered = catalog.filter((item) => {
    if (!includeArchives && item.id === "doc-deep-space") return false;
    return !q || item.title.toLowerCase().includes(q);
  });
  ctx.log(`returned ${filtered.length} doc stream(s)`);
  return filtered;
}
