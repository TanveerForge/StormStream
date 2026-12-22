const state = {
  plugins: [],
  problems: [],
  selectedPlugins: new Set(),
  activeSettingsPluginId: null,
};

function el(tag, attrs = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") node.className = v;
    else if (k === "text") node.textContent = v;
    else if (k.startsWith("on") && typeof v === "function") {
      node.addEventListener(k.slice(2).toLowerCase(), v);
    } else if (v !== undefined && v !== null) {
      node.setAttribute(k, String(v));
    }
  }
  for (const child of children) {
    if (typeof child === "string") node.appendChild(document.createTextNode(child));
    else if (child) node.appendChild(child);
  }
  return node;
}

let toastTimer;
function showToast(message) {
  const toast = document.getElementById("toast");
  toast.textContent = message;
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toast.hidden = true;
  }, 2600);
}

function openModal(title, obj) {
  document.getElementById("modalTitle").textContent = title;
  document.getElementById("modalBody").textContent = JSON.stringify(obj, null, 2);
  document.getElementById("inspectModal").hidden = false;
}

function closeModal() {
  document.getElementById("inspectModal").hidden = true;
}

async function api(url, options = {}) {
  const res = await fetch(url, {
    headers: { "Content-Type": "application/json" },
    ...options,
  });
  const data = await res.json();
  if (!res.ok) {
    const msg =
      data.error ||
      (Array.isArray(data.errors) ? data.errors.join("; ") : `Request failed (${res.status})`);
    throw new Error(msg);
  }
  return data;
}

function switchTab(name) {
  for (const btn of document.querySelectorAll(".tab")) {
    const active = btn.dataset.tab === name;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  }
  for (const panel of document.querySelectorAll(".panel")) {
    panel.classList.toggle("active", panel.id === `panel-${name}`);
  }
}

async function loadHealth() {
  const badge = document.getElementById("healthBadge");
  const meta = document.getElementById("engineMeta");
  try {
    const h = await api("/api/health");
    badge.textContent = `${h.pluginsLoaded} plugin${h.pluginsLoaded === 1 ? "" : "s"} online`;
    badge.classList.remove("error");
    meta.textContent = `${h.engine.name} v${h.engine.version} · API v${h.engine.apiVersion}`;
  } catch (err) {
    badge.textContent = "Offline";
    badge.classList.add("error");
    meta.textContent = err.message;
  }
}

function renderPluginChips() {
  const container = document.getElementById("pluginChips");
  container.replaceChildren();
  const allActive = state.selectedPlugins.size === 0;
  container.appendChild(
    el("button", {
      type: "button",
      class: `chip${allActive ? " active" : ""}`,
      text: "All Plugins",
      onClick: () => {
        state.selectedPlugins.clear();
        renderPluginChips();
        void runCollect();
      },
    }),
  );
  for (const p of state.plugins) {
    const active = state.selectedPlugins.has(p.id);
    container.appendChild(
      el("button", {
        type: "button",
        class: `chip${active ? " active" : ""}`,
        text: p.name,
        onClick: () => {
          if (state.selectedPlugins.has(p.id)) state.selectedPlugins.delete(p.id);
          else state.selectedPlugins.add(p.id);
          renderPluginChips();
          void runCollect();
        },
      }),
    );
  }
}

function renderPluginsTab() {
  const grid = document.getElementById("pluginsGrid");
  grid.replaceChildren();
  for (const p of state.plugins) {
    const badges = el("div", { class: "badges" }, [
      el("span", { class: "badge quality", text: `API v${p.apiVersion}` }),
      el("span", { class: "badge ok", text: `v${p.version}` }),
      ...p.capabilities.map((c) => el("span", { class: "badge", text: c })),
    ]);

    const actions = el("div", { class: "card-actions" }, [
      el("button", {
        type: "button",
        class: "btn btn-primary btn-sm",
        text: "Run Health Check",
        onClick: async () => {
          const op = p.capabilities.includes("test") ? "test" : p.capabilities[0];
          try {
            const res = await api(`/api/plugins/${encodeURIComponent(p.id)}/run`, {
              method: "POST",
              body: JSON.stringify({ operation: op, trace: true }),
            });
            openModal(`${p.name} — ${op}()`, res);
          } catch (err) {
            showToast(err.message);
          }
        },
      }),
      el("button", {
        type: "button",
        class: "btn btn-ghost btn-sm",
        text: "Configure",
        onClick: () => {
          state.activeSettingsPluginId = p.id;
          renderSettingsTab();
          switchTab("settings");
        },
      }),
    ]);

    grid.appendChild(
      el("article", { class: "card" }, [
        el("div", { class: "card-head" }, [
          el("div", {}, [
            el("h3", { class: "card-title", text: p.name }),
            el("p", { class: "muted", text: p.id }),
          ]),
        ]),
        el("p", { class: "muted", text: p.description || "No description provided." }),
        badges,
        el("p", {
          class: "url-line",
          text: p.domains.length > 0 ? `Domains: ${p.domains.join(", ")}` : "Domains: unrestricted",
        }),
        actions,
      ]),
    );
  }

  const wrap = document.getElementById("problemsWrap");
  const list = document.getElementById("problemsList");
  list.replaceChildren();
  if (state.problems.length === 0) {
    wrap.hidden = true;
  } else {
    wrap.hidden = false;
    for (const prob of state.problems) {
      list.appendChild(
        el("div", { class: "error-box" }, [
          el("strong", { text: prob.pluginPath }),
          document.createTextNode(`: ${prob.errors.join("; ")}`),
        ]),
      );
    }
  }
}

function isSettingVisible(spec, allSpecs, values, visiting = new Set()) {
  if (!spec.visibleWhen) return true;
  if (visiting.has(spec.key)) return false;
  visiting.add(spec.key);
  const parent = allSpecs.find((s) => s.key === spec.visibleWhen.key);
  if (!parent) return false;
  if (!isSettingVisible(parent, allSpecs, values, visiting)) return false;
  return values[parent.key] === spec.visibleWhen.equals;
}

function renderSettingsTab() {
  const tabs = document.getElementById("settingsPluginTabs");
  const wrap = document.getElementById("settingsFormWrap");
  tabs.replaceChildren();
  wrap.replaceChildren();

  if (state.plugins.length === 0) {
    wrap.appendChild(el("div", { class: "empty-state", text: "No plugins loaded." }));
    return;
  }
  if (!state.activeSettingsPluginId || !state.plugins.some((p) => p.id === state.activeSettingsPluginId)) {
    state.activeSettingsPluginId = state.plugins[0].id;
  }

  for (const p of state.plugins) {
    tabs.appendChild(
      el("button", {
        type: "button",
        class: `chip${p.id === state.activeSettingsPluginId ? " active" : ""}`,
        text: `${p.name} (${p.settingsCount})`,
        onClick: () => {
          state.activeSettingsPluginId = p.id;
          renderSettingsTab();
        },
      }),
    );
  }

  const plugin = state.plugins.find((p) => p.id === state.activeSettingsPluginId);
  if (!plugin || plugin.settings.length === 0) {
    wrap.appendChild(el("div", { class: "empty-state", text: "This plugin declares no settings." }));
    return;
  }

  const draft = { ...plugin.settingValues };
  const form = el("form");

  const rebuild = () => {
    form.replaceChildren();
    const groups = new Map();
    for (const s of plugin.settings) {
      if (!isSettingVisible(s, plugin.settings, draft)) continue;
      const g = s.group || "General";
      if (!groups.has(g)) groups.set(g, []);
      groups.get(g).push(s);
    }

    for (const [groupName, fields] of groups.entries()) {
      const box = el("div", { class: "settings-group" }, [el("h3", { text: groupName })]);
      for (const s of fields) {
        if (s.type === "boolean") {
          const cb = el("input", { type: "checkbox" });
          cb.checked = Boolean(draft[s.key]);
          cb.addEventListener("change", () => {
            draft[s.key] = cb.checked;
            rebuild();
          });
          box.appendChild(
            el("div", { class: "field-row" }, [
              el("div", {}, [
                el("strong", { text: s.label || s.key }),
                s.description ? el("div", { class: "muted", text: s.description }) : null,
              ]),
              cb,
            ]),
          );
          continue;
        }

        const field = el("div", { class: "field" }, [
          el("span", { text: s.label || s.key }),
        ]);

        if (s.type === "select" || s.type === "mirror") {
          const opts = s.type === "mirror" ? plugin.mirrors : s.options || [];
          const select = el("select");
          for (const opt of opts) {
            const option = el("option", { value: opt, text: opt });
            if (draft[s.key] === opt) option.selected = true;
            select.appendChild(option);
          }
          select.addEventListener("change", () => {
            draft[s.key] = select.value;
            rebuild();
          });
          field.appendChild(select);
        } else if (s.type === "number") {
          const input = el("input", {
            type: "number",
            value: draft[s.key] ?? "",
            min: s.min,
            max: s.max,
            step: s.step ?? "any",
            placeholder: s.placeholder ?? "",
          });
          input.addEventListener("input", () => {
            draft[s.key] = input.value === "" ? "" : Number(input.value);
          });
          field.appendChild(input);
        } else {
          const input = el("input", {
            type: "text",
            value: draft[s.key] ?? "",
            placeholder: s.placeholder ?? "",
          });
          input.addEventListener("input", () => {
            draft[s.key] = input.value;
          });
          field.appendChild(input);
        }

        if (s.description) field.appendChild(el("small", { text: s.description }));
        box.appendChild(field);
      }
      form.appendChild(box);
    }

    form.appendChild(
      el("div", { class: "form-actions" }, [
        el("button", { type: "submit", class: "btn btn-primary", text: "Save Settings" }),
      ]),
    );
  };

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    try {
      const saved = await api(`/api/plugins/${encodeURIComponent(plugin.id)}/settings`, {
        method: "POST",
        body: JSON.stringify({ values: draft }),
      });
      plugin.settingValues = saved.values;
      plugin.visibleSettingKeys = saved.visibleKeys;
      showToast(`Saved settings for ${plugin.name}`);
      void runCollect();
    } catch (err) {
      showToast(err.message);
    }
  });

  rebuild();
  wrap.appendChild(form);
}

async function runCollect() {
  const query = document.getElementById("queryInput").value.trim();
  const operation = document.getElementById("operationSelect").value;
  const grid = document.getElementById("resultsGrid");
  const statsBar = document.getElementById("collectStats");
  const empty = document.getElementById("resultsEmpty");
  grid.replaceChildren();

  try {
    const body = { query, operation };
    if (state.selectedPlugins.size > 0) body.pluginIds = [...state.selectedPlugins];
    const data = await api("/api/collect", {
      method: "POST",
      body: JSON.stringify(body),
    });

    const st = data.stats;
    statsBar.hidden = false;
    statsBar.replaceChildren(
      el("span", {}, ["Plugins run: ", el("strong", { text: String(st.pluginsRun) })]),
      el("span", {}, ["Results: ", el("strong", { text: String(data.results.length) })]),
      el("span", {}, ["Duplicates removed: ", el("strong", { text: String(st.duplicatesRemoved) })]),
      el("span", {}, ["Failures: ", el("strong", { text: String(st.pluginsFailed) })]),
    );

    if (data.results.length === 0) {
      empty.hidden = false;
      return;
    }
    empty.hidden = true;

    for (const r of data.results) {
      const badges = el("div", { class: "badges" });
      if (r.quality) badges.appendChild(el("span", { class: "badge quality", text: r.quality }));
      if (r.format) badges.appendChild(el("span", { class: "badge", text: r.format }));
      if (r.codec) badges.appendChild(el("span", { class: "badge", text: r.codec }));
      if (r.hdr) badges.appendChild(el("span", { class: "badge warn", text: r.hdr }));
      if (r.isLive) badges.appendChild(el("span", { class: "badge live", text: "LIVE" }));
      if (r.isDownload) badges.appendChild(el("span", { class: "badge ok", text: "DL" }));

      grid.appendChild(
        el("article", { class: "card" }, [
          el("div", { class: "card-head" }, [
            el("h3", { class: "card-title", text: r.title }),
            el("span", { class: "badge", text: r.source || r.type }),
          ]),
          badges,
          el("p", { class: "url-line", text: r.url }),
          el("div", { class: "card-actions" }, [
            el("button", {
              type: "button",
              class: "btn btn-ghost btn-sm",
              text: "Copy URL",
              onClick: async () => {
                try {
                  await navigator.clipboard.writeText(r.url);
                  showToast("Stream URL copied");
                } catch {
                  openModal("Stream URL", { url: r.url });
                }
              },
            }),
            el("button", {
              type: "button",
              class: "btn btn-ghost btn-sm",
              text: "Inspect",
              onClick: () => openModal(r.title, r),
            }),
          ]),
        ]),
      );
    }
  } catch (err) {
    empty.hidden = false;
    empty.textContent = err.message;
  }
}

async function loadPlugins() {
  const data = await api("/api/plugins");
  state.plugins = data.plugins;
  state.problems = data.problems;
  renderPluginChips();
  renderPluginsTab();
  renderSettingsTab();
}

async function boot() {
  for (const btn of document.querySelectorAll(".tab")) {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  }
  document.getElementById("modalCloseBtn").addEventListener("click", closeModal);
  document.getElementById("inspectModal").addEventListener("click", (e) => {
    if (e.target.id === "inspectModal") closeModal();
  });
  document.getElementById("searchForm").addEventListener("submit", (e) => {
    e.preventDefault();
    void runCollect();
  });
  document.getElementById("operationSelect").addEventListener("change", () => void runCollect());
  document.getElementById("reloadBtn").addEventListener("click", async () => {
    try {
      await api("/api/plugins/reload", { method: "POST" });
      await Promise.all([loadHealth(), loadPlugins(), runCollect()]);
      showToast("Plugins reloaded");
    } catch (err) {
      showToast(err.message);
    }
  });

  document.getElementById("fillSampleCollectionBtn").addEventListener("click", () => {
    document.getElementById("repoUrlInput").value = "";
    document.getElementById("repoJsonInput").value = JSON.stringify(
      {
        format: "stream-plugin-engine-collection",
        version: 1,
        name: "StormStream Community Hub",
        repositories: [
          "https://plugins.example.com/registry.json",
          "https://mirrors.example.net/registry.json",
        ],
      },
      null,
      2,
    );
  });

  document.getElementById("registryForm").addEventListener("submit", async (e) => {
    e.preventDefault();
    const out = document.getElementById("registryResult");
    out.replaceChildren();
    const url = document.getElementById("repoUrlInput").value.trim();
    const rawJson = document.getElementById("repoJsonInput").value.trim();
    try {
      const body = rawJson ? { payload: JSON.parse(rawJson) } : { url };
      const res = await api("/api/registry/inspect", {
        method: "POST",
        body: JSON.stringify(body),
      });
      if (res.kind === "collection") {
        out.appendChild(
          el("div", { class: "card" }, [
            el("h3", { class: "card-title", text: `Valid Collection: ${res.name}` }),
            el("p", { class: "muted", text: `${res.repositories.length} repositories verified` }),
            ...res.repositories.map((u) => el("div", { class: "url-line", text: u })),
          ]),
        );
      } else {
        out.appendChild(
          el("div", { class: "card" }, [
            el("h3", { class: "card-title", text: `Valid Feed: ${res.name}` }),
            el("p", { class: "muted", text: `${res.plugins.length} plugin(s)` }),
            ...res.plugins.map((p) =>
              el("div", { class: "field-row" }, [
                el("div", {}, [
                  el("strong", { text: `${p.name} v${p.version}` }),
                  el("div", { class: "muted", text: `${p.id} · API v${p.apiVersion}` }),
                ]),
                el("span", {
                  class: `badge ${p.installedVersion ? "ok" : "quality"}`,
                  text: p.installedVersion ? `Installed v${p.installedVersion}` : "Available",
                }),
              ]),
            ),
          ]),
        );
      }
    } catch (err) {
      out.appendChild(el("div", { class: "error-box", text: err.message }));
    }
  });

  await Promise.all([loadHealth(), loadPlugins()]);
  await runCollect();
}

void boot();
