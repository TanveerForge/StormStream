package dev.stormstream.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

@Serializable
data class EngineInfo(
    val name: String,
    val version: String,
    val apiVersion: Int,
    val engine: String,
)

@Serializable
data class VisibleWhen(
    val key: String,
    val equals: JsonElement,
)

@Serializable
data class PluginSettingSpec(
    val key: String,
    val type: String,
    val default: JsonElement? = null,
    val label: String? = null,
    val description: String? = null,
    val options: List<String>? = null,
    val group: String? = null,
    val placeholder: String? = null,
    val min: Double? = null,
    val max: Double? = null,
    val step: Double? = null,
    val visibleWhen: VisibleWhen? = null,
)

@Serializable
data class PluginManifest(
    val id: String,
    val name: String,
    val version: String,
    val entry: String,
    val author: String? = null,
    val description: String? = null,
    val apiVersion: Int = 1,
    val domains: List<String> = emptyList(),
    val mirrors: List<String> = emptyList(),
    val settings: List<PluginSettingSpec> = emptyList(),
)

@Serializable
data class PluginPackagePayload(
    val manifest: PluginManifest,
    val files: Map<String, String>,
)

@Serializable
data class SourceSubtitle(
    val url: String,
    val lang: String? = null,
    val label: String? = null,
    val format: String? = null,
)

@Serializable
data class SourceSkipTiming(
    val start: Double,
    val end: Double,
    val type: String,
)

@Serializable
data class MediaItem(
    val id: String,
    val title: String,
    val type: String = "source",
    val url: String,
    val quality: String? = null,
    val format: String? = null,
    val source: String? = null,
    val poster: String? = null,
    val backdrop: String? = null,
    val description: String? = null,
    val year: Int? = null,
    val isLive: Boolean? = null,
    val isDownload: Boolean? = null,
    val bitrate: Long? = null,
    val codec: String? = null,
    val hdr: String? = null,
    val audioLanguages: List<String>? = null,
    val sizeBytes: Long? = null,
    val skipTimings: List<SourceSkipTiming>? = null,
    val headers: Map<String, String>? = null,
    val subtitles: List<SourceSubtitle>? = null,
    val pluginId: String = "",
)

@Serializable
data class ExecutionTrace(
    val durationMs: Double = 0.0,
    val httpRequests: Long = 0,
    val httpBytes: Long = 0,
    val httpTimeMs: Double = 0.0,
    val blockedDomains: Long = 0,
    val htmlParses: Long = 0,
    val htmlSelects: Long = 0,
    val htmlExtracts: Long = 0,
    val bytecodeCacheHit: Boolean = false,
)

@Serializable
data class PluginRunOutput(
    val success: Boolean,
    val value: JsonElement? = null,
    val normalized: List<MediaItem>? = null,
    val error: String? = null,
    val logs: List<String> = emptyList(),
    val persistedStore: JsonObject = JsonObject(emptyMap()),
    val storeDirty: Boolean = false,
    val trace: ExecutionTrace = ExecutionTrace(),
)

@Serializable
data class NormalizeAndRankResponse(
    val ok: Boolean,
    val results: List<MediaItem> = emptyList(),
    val duplicatesRemoved: Int = 0,
    val errors: List<String> = emptyList(),
    val error: String? = null,
)

@Serializable
data class WatchHistoryEntry(
    val id: String,
    val pluginId: String,
    val title: String,
    val url: String,
    val quality: String? = null,
    val format: String? = null,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val updatedAtMs: Long = System.currentTimeMillis(),
)

data class InstalledPlugin(
    val manifest: PluginManifest,
    val files: Map<String, String>,
    val capabilities: List<String>,
    val storeValues: Map<String, JsonElement>,
    val effectiveDomains: List<String>,
    val isBundled: Boolean = false,
)

data class CollectResult(
    val items: List<MediaItem>,
    val duplicatesRemoved: Int,
    val pluginTraces: Map<String, ExecutionTrace>,
    val logs: List<String>,
    val errors: List<String>,
    val totalMs: Double,
)
