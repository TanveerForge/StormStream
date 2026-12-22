package dev.stormstream

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.viewmodel.compose.viewModel
import dev.stormstream.core.MediaItem
import dev.stormstream.ui.MainViewModel
import dev.stormstream.ui.screens.DetailsScreen
import dev.stormstream.ui.screens.HomeScreen
import dev.stormstream.ui.screens.PlayerScreen
import dev.stormstream.ui.screens.PluginsLabScreen
import dev.stormstream.ui.screens.SearchScreen
import dev.stormstream.ui.theme.SlateSurface
import dev.stormstream.ui.theme.StormStreamTheme

private enum class AppTab(val label: String) {
    HOME("Home"),
    SEARCH("Search"),
    PLUGINS("Plugins"),
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            StormStreamTheme {
                val vm: MainViewModel = viewModel()
                val state by vm.state.collectAsState()
                var activeTab by remember { mutableStateOf(AppTab.HOME) }
                var showingDetails by remember { mutableStateOf(false) }
                val snackbar = remember { SnackbarHostState() }

                LaunchedEffect(state.toast) {
                    state.toast?.let {
                        snackbar.showSnackbar(it)
                        vm.clearToast()
                    }
                }

                // Full-screen Media3 player overlay
                val playerItem = state.activePlayerItem
                if (playerItem != null) {
                    val resumePos = state.history.firstOrNull { it.url == playerItem.url }?.positionMs ?: 0L
                    BackHandler { vm.closePlayer(0L, 0L) }
                    PlayerScreen(
                        item = playerItem,
                        startPositionMs = resumePos,
                        onClose = { pos, dur -> vm.closePlayer(pos, dur) },
                    )
                    return@StormStreamTheme
                }

                BackHandler(enabled = showingDetails) { showingDetails = false }

                Scaffold(
                    snackbarHost = { SnackbarHost(snackbar) },
                    bottomBar = {
                        if (!showingDetails) {
                            NavigationBar(containerColor = SlateSurface) {
                                NavigationBarItem(
                                    selected = activeTab == AppTab.HOME,
                                    onClick = { activeTab = AppTab.HOME },
                                    icon = { Icon(Icons.Rounded.Home, contentDescription = null) },
                                    label = { Text(AppTab.HOME.label) },
                                )
                                NavigationBarItem(
                                    selected = activeTab == AppTab.SEARCH,
                                    onClick = { activeTab = AppTab.SEARCH },
                                    icon = { Icon(Icons.Rounded.Search, contentDescription = null) },
                                    label = { Text(AppTab.SEARCH.label) },
                                )
                                NavigationBarItem(
                                    selected = activeTab == AppTab.PLUGINS,
                                    onClick = { activeTab = AppTab.PLUGINS },
                                    icon = { Icon(Icons.Rounded.Extension, contentDescription = null) },
                                    label = { Text(AppTab.PLUGINS.label) },
                                )
                            }
                        }
                    },
                ) { innerPadding ->
                    Box(modifier = Modifier.padding(innerPadding)) {
                        if (showingDetails) {
                            DetailsScreen(
                                state = state,
                                onBack = { showingDetails = false },
                                onPlay = { vm.startPlayback(it) },
                            )
                        } else {
                            when (activeTab) {
                                AppTab.HOME -> HomeScreen(
                                    state = state,
                                    onRefresh = vm::refreshAll,
                                    onItemClick = {
                                        vm.openDetails(it)
                                        showingDetails = true
                                    },
                                    onPlayClick = vm::startPlayback,
                                    onResumeClick = { entry ->
                                        vm.startPlayback(
                                            MediaItem(
                                                id = entry.id,
                                                pluginId = entry.pluginId,
                                                title = entry.title,
                                                url = entry.url,
                                                quality = entry.quality,
                                                format = entry.format,
                                            ),
                                        )
                                    },
                                )
                                AppTab.SEARCH -> SearchScreen(
                                    state = state,
                                    onQueryChange = vm::updateSearchQuery,
                                    onRunSearch = { vm.runSearch() },
                                    onTogglePlugin = vm::toggleSearchPluginFilter,
                                    onItemClick = {
                                        vm.openDetails(it)
                                        showingDetails = true
                                    },
                                )
                                AppTab.PLUGINS -> PluginsLabScreen(
                                    state = state,
                                    onRunCapability = vm::runTesterCapability,
                                    onSaveSettings = vm::savePluginSettings,
                                    onValidateRepoUrl = vm::validateRegistryUrl,
                                    onValidateRepoJson = vm::validateRegistryJson,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
