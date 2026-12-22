package dev.stormstream.core

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File

private val Context.stormDataStore by preferencesDataStore(name = "stormstream_prefs")

/**
 * Orchestrates bundled + installed plugins, persistent per-plugin store maps,
 * watch history/resume positions, and Rust-backed execution/normalization.
 */
class PluginRepository(private val context: Context) {
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        prettyPrint = true
    }

    private val storesDir: File = File(context.filesDir, "plugin_stores").apply { mkdirs() }
    private val historyKey = stringPreferencesKey("watch_history_v1")
    private val reposKey = stringPreferencesKey("repositories_v1")

    suspend fun getEngineInfo(): EngineInfo = withContext(Dispatchers.IO) {
        json.decodeFromString<EngineInfo>(StormStreamNative.engineInfo())
    }

    suspend fun loadInstalledPlugins(): List<InstalledPlugin> = withContext(Dispatchers.IO) {
        val result = mutableListOf<InstalledPlugin>()
        val assetDirs = context.assets.list("plugins") ?: emptyArray()
        for (dir in assetDirs.sorted()) {
            val basePath = "plugins/$dir"
            val files = context.assets.list(basePath) ?: continue
            if (!files.contains("manifest.json")) continue
            val manifestRaw = context.assets.open("$basePath/manifest.json").bufferedReader().use { it.readText() }
            val validated = json.parseToJsonElement(StormStreamNative.validateManifest(manifestRaw)).jsonObject
            if (validated["ok"]?.jsonPrimitive?.booleanOrNull != true) continue
            val manifest = json.decodeFromJsonElement(PluginManifest.serializer(), validated["manifest"]!!)

            val jsFiles = mutableMapOf<String, String>()
            for (f in files) {
                if (f.endsWith(".js")) {
                    jsFiles[f] = context.assets.open("$basePath/$f").bufferedReader().use { it.readText() }
                }
            }
            val pkgJson = json.encodeToString(PluginPackagePayload(manifest, jsFiles))
            val capsResp = json.parseToJsonElement(StormStreamNative.inspectCapabilities(pkgJson)).jsonObject
            val caps = capsResp["capabilities"]?.jsonArray?.map { it.jsonPrimitive.content } ?: emptyList()

            val effective = (manifest.domains + manifest.mirrors).distinct()
            result += InstalledPlugin(
                manifest = manifest,
                files = jsFiles,
                capabilities = caps,
                storeValues = loadStore(manifest.id),
                effectiveDomains = effective,
                isBundled = true,
            )
        }
        result.sortedBy { it.manifest.name.lowercase() }
    }

    fun loadStore(pluginId: String): Map<String, JsonElement> {
        val file = storeFile(pluginId)
        if (!file.exists()) return emptyMap()
        return runCatching {
            json.parseToJsonElement(file.readText()).jsonObject.toMap()
        }.getOrDefault(emptyMap())
    }

    suspend fun saveSettings(
        plugin: InstalledPlugin,
        incoming: Map<String, JsonElement>,
    ): Result<Map<String, JsonElement>> = withContext(Dispatchers.IO) {
        val current = loadStore(plugin.manifest.id)
        val respRaw = StormStreamNative.validateSettingsUpdate(
            manifestJson = json.encodeToString(plugin.manifest),
            incomingJson = json.encodeToString(JsonObject(incoming)),
            currentJson = json.encodeToString(JsonObject(current)),
        )
        val resp = json.parseToJsonElement(respRaw).jsonObject
        if (resp["ok"]?.jsonPrimitive?.booleanOrNull != true) {
            val errs = resp["errors"]?.jsonArray?.joinToString("; ") { it.jsonPrimitive.content } ?: "Validation failed"
            return@withContext Result.failure(IllegalArgumentException(errs))
        }
        val merged = resp["values"]!!.jsonObject.toMap()
        writeStoreAtomic(plugin.manifest.id, merged)
        Result.success(merged)
    }

    suspend fun runCapability(
        plugin: InstalledPlugin,
        capability: String,
        args: List<JsonElement> = emptyList(),
    ): PluginRunOutput = withContext(Dispatchers.IO) {
        val pkgJson = json.encodeToString(PluginPackagePayload(plugin.manifest, plugin.files))
        val argsJson = json.encodeToString(JsonArray(args))
        val storeJson = json.encodeToString(JsonObject(loadStore(plugin.manifest.id)))
        val domainsJson = json.encodeToString(plugin.effectiveDomains)
        val bridge = HttpBridge(domainsJson)

        val outRaw = StormStreamNative.runPlugin(pkgJson, capability, argsJson, storeJson, bridge)
        val output = json.decodeFromString<PluginRunOutput>(outRaw)
        if (output.storeDirty) {
            writeStoreAtomic(plugin.manifest.id, output.persistedStore.toMap())
        }
        output
    }

    suspend fun collectAcrossPlugins(
        plugins: List<InstalledPlugin>,
        capability: String,
        query: String = "",
    ): CollectResult = withContext(Dispatchers.IO) {
        val t0 = System.nanoTime()
        val batches = mutableListOf<JsonElement>()
        val traces = mutableMapOf<String, ExecutionTrace>()
        val logs = mutableListOf<String>()
        val errors = mutableListOf<String>()
        val urlToPlugin = mutableMapOf<String, String>()

        val args = if (query.isNotBlank()) listOf(JsonObject(mapOf("query" to JsonPrimitive(query)))) else emptyList()
        for (p in plugins) {
            if (!p.capabilities.contains(capability)) continue
            val out = runCapability(p, capability, args)
            traces[p.manifest.id] = out.trace
            logs.addAll(out.logs.map { "[${p.manifest.id}] $it" })
            if (!out.success) {
                errors += "${p.manifest.name}: ${out.error ?: "Failed"}"
                continue
            }
            val arr = out.value as? JsonArray
            if (arr != null) {
                batches.add(arr)
                for (el in arr) {
                    val u = (el as? JsonObject)?.get("url")?.jsonPrimitive?.content ?: continue
                    urlToPlugin.putIfAbsent(u, p.manifest.id)
                }
            }
        }

        val normRaw = StormStreamNative.normalizeAndRank(json.encodeToString(JsonArray(batches)))
        val norm = json.decodeFromString<NormalizeAndRankResponse>(normRaw)
        val enriched = norm.results.map { item ->
            item.copy(pluginId = urlToPlugin[item.url] ?: "")
        }
        val elapsedMs = (System.nanoTime() - t0) / 1_000_000.0
        CollectResult(
            items = enriched,
            duplicatesRemoved = norm.duplicatesRemoved,
            pluginTraces = traces,
            logs = logs,
            errors = errors + norm.errors,
            totalMs = elapsedMs,
        )
    }

    suspend fun validateRegistryJson(rawJson: String): String = withContext(Dispatchers.IO) {
        StormStreamNative.validateRegistry(rawJson)
    }

    suspend fun fetchAndValidateRegistry(url: String): String = withContext(Dispatchers.IO) {
        val bridge = HttpBridge("[]")
        val reqJson = json.encodeToString(JsonObject(mapOf("method" to JsonPrimitive("GET"), "url" to JsonPrimitive(url))))
        val respObj = json.parseToJsonElement(bridge.execute(reqJson)).jsonObject
        if (respObj["ok"]?.jsonPrimitive?.booleanOrNull != true) {
            val err = respObj["error"]?.jsonPrimitive?.content ?: "Fetch failed"
            return@withContext """{"ok":false,"errors":["$err"]}"""
        }
        val body = respObj["value"]?.jsonObject?.get("body")?.jsonPrimitive?.content ?: ""
        StormStreamNative.validateRegistry(body)
    }

    suspend fun getSavedRepositories(): List<String> {
        val raw = context.stormDataStore.data.first()[reposKey] ?: return emptyList()
        return runCatching { json.decodeFromString<List<String>>(raw) }.getOrDefault(emptyList())
    }

    suspend fun addRepository(url: String) {
        val current = getSavedRepositories().toMutableList()
        if (!current.contains(url)) {
            current += url
            context.stormDataStore.edit { it[reposKey] = json.encodeToString(current) }
        }
    }

    suspend fun getWatchHistory(): List<WatchHistoryEntry> {
        val raw = context.stormDataStore.data.first()[historyKey] ?: return emptyList()
        return runCatching { json.decodeFromString<List<WatchHistoryEntry>>(raw) }.getOrDefault(emptyList())
    }

    suspend fun saveWatchProgress(entry: WatchHistoryEntry) {
        val current = getWatchHistory().filterNot { it.url == entry.url }.toMutableList()
        current.add(0, entry)
        val capped = current.take(40)
        context.stormDataStore.edit { it[historyKey] = json.encodeToString(capped) }
    }

    private fun storeFile(pluginId: String): File {
        val stem = pluginId.replace(Regex("[^a-zA-Z0-9._-]"), "_")
        return File(storesDir, "$stem.json")
    }

    private fun writeStoreAtomic(pluginId: String, values: Map<String, JsonElement>) {
        val target = storeFile(pluginId)
        val tmp = File(storesDir, "${target.name}.tmp")
        tmp.writeText(json.encodeToString(JsonObject(values)))
        if (!tmp.renameTo(target)) {
            target.writeText(tmp.readText())
            tmp.delete()
        }
    }
}
