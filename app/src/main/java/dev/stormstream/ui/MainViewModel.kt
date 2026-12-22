package dev.stormstream.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.stormstream.core.CollectResult
import dev.stormstream.core.EngineInfo
import dev.stormstream.core.InstalledPlugin
import dev.stormstream.core.MediaItem
import dev.stormstream.core.PluginRepository
import dev.stormstream.core.PluginRunOutput
import dev.stormstream.core.WatchHistoryEntry
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive

data class StormUiState(
    val loading: Boolean = true,
    val engineInfo: EngineInfo? = null,
    val plugins: List<InstalledPlugin> = emptyList(),
    val homeFeed: CollectResult? = null,
    val searchQuery: String = "",
    val searchFilterPluginIds: Set<String> = emptySet(),
    val searchResult: CollectResult? = null,
    val searching: Boolean = false,
    val selectedItem: MediaItem? = null,
    val detailsItems: List<MediaItem> = emptyList(),
    val episodesItems: List<MediaItem> = emptyList(),
    val sourceItems: List<MediaItem> = emptyList(),
    val detailsLoading: Boolean = false,
    val history: List<WatchHistoryEntry> = emptyList(),
    val savedRepos: List<String> = emptyList(),
    val registryReport: String? = null,
    val lastTesterOutput: PluginRunOutput? = null,
    val lastTesterLabel: String? = null,
    val activePlayerItem: MediaItem? = null,
    val toast: String? = null,
)

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = PluginRepository(application)

    private val _state = MutableStateFlow(StormUiState())
    val state: StateFlow<StormUiState> = _state.asStateFlow()

    init {
        refreshAll()
    }

    fun refreshAll() {
        viewModelScope.launch {
            _state.update { it.copy(loading = true) }
            val info = runCatching { repo.getEngineInfo() }.getOrNull()
            val plugins = repo.loadInstalledPlugins()
            val history = repo.getWatchHistory()
            val repos = repo.getSavedRepositories()
            val home = repo.collectAcrossPlugins(plugins, capability = "home")
            _state.update {
                it.copy(
                    loading = false,
                    engineInfo = info,
                    plugins = plugins,
                    homeFeed = home,
                    history = history,
                    savedRepos = repos,
                )
            }
            if (_state.value.searchResult == null) {
                runSearch("")
            }
        }
    }

    fun updateSearchQuery(query: String) {
        _state.update { it.copy(searchQuery = query) }
    }

    fun toggleSearchPluginFilter(pluginId: String) {
        _state.update { st ->
            val next = if (pluginId.isEmpty()) {
                emptySet()
            } else if (st.searchFilterPluginIds.contains(pluginId)) {
                st.searchFilterPluginIds - pluginId
            } else {
                st.searchFilterPluginIds + pluginId
            }
            st.copy(searchFilterPluginIds = next)
        }
        runSearch(_state.value.searchQuery)
    }

    fun runSearch(query: String = _state.value.searchQuery) {
        viewModelScope.launch {
            val st = _state.value
            _state.update { it.copy(searching = true, searchQuery = query) }
            val targets = if (st.searchFilterPluginIds.isEmpty()) {
                st.plugins
            } else {
                st.plugins.filter { st.searchFilterPluginIds.contains(it.manifest.id) }
            }
            val cap = if (query.isBlank()) "sources" else "search"
            val result = repo.collectAcrossPlugins(targets, capability = cap, query = query)
            _state.update { it.copy(searching = false, searchResult = result) }
        }
    }

    fun openDetails(item: MediaItem) {
        _state.update {
            it.copy(
                selectedItem = item,
                detailsLoading = true,
                detailsItems = emptyList(),
                episodesItems = emptyList(),
                sourceItems = listOf(item),
            )
        }
        viewModelScope.launch {
            val plugin = _state.value.plugins.firstOrNull { it.manifest.id == item.pluginId }
            if (plugin == null) {
                _state.update { it.copy(detailsLoading = false) }
                return@launch
            }
            val details = if (plugin.capabilities.contains("getDetails")) {
                val out = repo.runCapability(plugin, "getDetails", listOf(JsonPrimitive(item.id)))
                out.normalized ?: emptyList()
            } else {
                emptyList()
            }
            val episodes = if (plugin.capabilities.contains("getEpisodes")) {
                val out = repo.runCapability(plugin, "getEpisodes", listOf(JsonPrimitive(item.id)))
                out.normalized ?: emptyList()
            } else {
                emptyList()
            }
            val sources = repo.collectAcrossPlugins(
                _state.value.plugins,
                capability = "sources",
                query = item.title,
            ).items.ifEmpty { listOf(item) }
            _state.update {
                it.copy(
                    detailsLoading = false,
                    detailsItems = details,
                    episodesItems = episodes,
                    sourceItems = sources,
                )
            }
        }
    }

    fun startPlayback(item: MediaItem) {
        _state.update { it.copy(activePlayerItem = item) }
    }

    fun closePlayer(positionMs: Long, durationMs: Long) {
        val item = _state.value.activePlayerItem
        _state.update { it.copy(activePlayerItem = null) }
        if (item != null && positionMs > 0L) {
            viewModelScope.launch {
                repo.saveWatchProgress(
                    WatchHistoryEntry(
                        id = item.id,
                        pluginId = item.pluginId,
                        title = item.title,
                        url = item.url,
                        quality = item.quality,
                        format = item.format,
                        positionMs = positionMs,
                        durationMs = durationMs,
                    ),
                )
                _state.update { it.copy(history = repo.getWatchHistory()) }
            }
        }
    }

    fun runTesterCapability(plugin: InstalledPlugin, capability: String, query: String = "") {
        viewModelScope.launch {
            val args = when {
                capability == "getDetails" && query.isNotBlank() -> listOf(JsonPrimitive(query))
                query.isNotBlank() -> listOf(JsonPrimitive(query))
                else -> emptyList()
            }
            val out = repo.runCapability(plugin, capability, args)
            _state.update {
                it.copy(
                    lastTesterOutput = out,
                    lastTesterLabel = "${plugin.manifest.name} · $capability()",
                    toast = if (out.success) {
                        "$capability() finished in ${"%.1f".format(out.trace.durationMs)} ms"
                    } else {
                        out.error ?: "Execution failed"
                    },
                )
            }
        }
    }

    fun savePluginSettings(plugin: InstalledPlugin, values: Map<String, JsonElement>) {
        viewModelScope.launch {
            repo.saveSettings(plugin, values)
                .onSuccess { updated ->
                    val refreshedPlugins = _state.value.plugins.map {
                        if (it.manifest.id == plugin.manifest.id) it.copy(storeValues = updated) else it
                    }
                    val home = repo.collectAcrossPlugins(refreshedPlugins, capability = "home")
                    _state.update {
                        it.copy(
                            plugins = refreshedPlugins,
                            homeFeed = home,
                            toast = "Saved settings for ${plugin.manifest.name}",
                        )
                    }
                    runSearch(_state.value.searchQuery)
                }
                .onFailure { err ->
                    _state.update { it.copy(toast = err.message ?: "Settings invalid") }
                }
        }
    }

    fun validateRegistryUrl(url: String) {
        viewModelScope.launch {
            val report = repo.fetchAndValidateRegistry(url.trim())
            if (report.contains(""""ok":true""")) {
                repo.addRepository(url.trim())
            }
            _state.update {
                it.copy(
                    registryReport = report,
                    savedRepos = repo.getSavedRepositories(),
                )
            }
        }
    }

    fun validateRegistryJson(raw: String) {
        viewModelScope.launch {
            val report = repo.validateRegistryJson(raw)
            _state.update { it.copy(registryReport = report) }
        }
    }

    fun clearToast() {
        _state.update { it.copy(toast = null) }
    }
}
