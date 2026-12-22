package dev.stormstream.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.stormstream.core.MediaItem
import dev.stormstream.core.WatchHistoryEntry
import dev.stormstream.ui.StormUiState
import dev.stormstream.ui.theme.IndigoAccent
import dev.stormstream.ui.theme.MintOk
import dev.stormstream.ui.theme.RoseDanger
import dev.stormstream.ui.theme.SkyAccent
import dev.stormstream.ui.theme.SlateElevated
import dev.stormstream.ui.theme.SlateSurface
import dev.stormstream.ui.theme.TextMuted

@Composable
fun HomeScreen(
    state: StormUiState,
    onRefresh: () -> Unit,
    onItemClick: (MediaItem) -> Unit,
    onPlayClick: (MediaItem) -> Unit,
    onResumeClick: (WatchHistoryEntry) -> Unit,
) {
    if (state.loading) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = SkyAccent)
        }
        return
    }

    val allItems = state.homeFeed?.items.orEmpty()
    val hero = allItems.firstOrNull()
    val liveItems = allItems.filter { it.isLive == true }
    val grouped = allItems.groupBy { it.source ?: "Streams" }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column {
                    Text(
                        "StormStream",
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.Bold,
                    )
                    val meta = state.engineInfo?.let {
                        "Rust ${it.version} · QuickJS API v${it.apiVersion} · ${state.plugins.size} plugins"
                    } ?: "Loading engine…"
                    Text(meta, style = MaterialTheme.typography.bodySmall, color = TextMuted)
                }
                IconButton(onClick = onRefresh) {
                    Icon(Icons.Rounded.Refresh, contentDescription = "Refresh")
                }
            }
        }

        if (hero != null) {
            item {
                HeroCard(item = hero, onPlay = { onPlayClick(hero) }, onDetails = { onItemClick(hero) })
            }
        }

        state.homeFeed?.let { feed ->
            item {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    StatPill("${feed.items.size} streams")
                    StatPill("${feed.duplicatesRemoved} deduped")
                    StatPill("${"%.1f".format(feed.totalMs)} ms", highlight = MintOk)
                }
            }
        }

        if (state.history.isNotEmpty()) {
            item {
                SectionTitle("Continue Watching")
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(state.history) { entry ->
                        ContinueCard(entry = entry, onClick = { onResumeClick(entry) })
                    }
                }
            }
        }

        if (liveItems.isNotEmpty()) {
            item {
                SectionTitle("Live Now")
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(liveItems) { item ->
                        MediaTile(item = item, onClick = { onItemClick(item) })
                    }
                }
            }
        }

        grouped.forEach { (sourceName, itemsList) ->
            item(key = sourceName) {
                SectionTitle(sourceName)
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(itemsList) { item ->
                        MediaTile(item = item, onClick = { onItemClick(item) })
                    }
                }
            }
        }
    }
}

@Composable
private fun HeroCard(
    item: MediaItem,
    onPlay: () -> Unit,
    onDetails: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(
                Brush.linearGradient(
                    listOf(Color(0xFF132238), Color(0xFF1D1B3B), Color(0xFF0E1624)),
                ),
            )
            .clickable(onClick = onDetails)
            .padding(20.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                item.quality?.let { Badge(it, SkyAccent) }
                item.hdr?.let { Badge(it.uppercase(), IndigoAccent) }
                item.format?.let { Badge(it.uppercase(), TextMuted) }
            }
            Text(
                item.title,
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                item.source ?: "Plugin stream",
                style = MaterialTheme.typography.bodyMedium,
                color = TextMuted,
            )
            Spacer(Modifier.height(4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(
                    onClick = onPlay,
                    colors = ButtonDefaults.buttonColors(containerColor = SkyAccent),
                ) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = null)
                    Spacer(Modifier.width(6.dp))
                    Text("Play Now", fontWeight = FontWeight.SemiBold)
                }
                Button(
                    onClick = onDetails,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = SlateElevated,
                        contentColor = MaterialTheme.colorScheme.onSurface,
                    ),
                ) {
                    Text("Details & Sources")
                }
            }
        }
    }
}

@Composable
fun SectionTitle(title: String) {
    Text(
        title,
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
    )
}

@Composable
private fun ContinueCard(entry: WatchHistoryEntry, onClick: () -> Unit) {
    val progress = if (entry.durationMs > 0L) {
        (entry.positionMs.toFloat() / entry.durationMs.toFloat()).coerceIn(0f, 1f)
    } else 0f
    Card(
        modifier = Modifier
            .width(200.dp)
            .clickable(onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = SlateSurface),
        shape = RoundedCornerShape(14.dp),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(entry.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold)
            Text(
                listOfNotNull(entry.quality, entry.format?.uppercase()).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = TextMuted,
            )
            LinearProgressIndicator(
                progress = { progress },
                modifier = Modifier.fillMaxWidth(),
                color = SkyAccent,
                trackColor = SlateElevated,
            )
        }
    }
}

@Composable
fun MediaTile(item: MediaItem, onClick: () -> Unit) {
    Card(
        modifier = Modifier
            .width(176.dp)
            .clickable(onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = SlateSurface),
        shape = RoundedCornerShape(16.dp),
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(82.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(
                        Brush.verticalGradient(
                            if (item.isLive == true) {
                                listOf(Color(0xFF451A24), Color(0xFF1A1E2C))
                            } else {
                                listOf(Color(0xFF162742), Color(0xFF121826))
                            },
                        ),
                    )
                    .padding(10.dp),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (item.isLive == true) {
                        Badge("LIVE", RoseDanger)
                    } else {
                        item.quality?.let { Badge(it, SkyAccent) }
                    }
                    item.format?.let { Badge(it.uppercase(), TextMuted) }
                }
            }
            Text(
                item.title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                listOfNotNull(item.codec?.uppercase(), item.hdr?.uppercase()).joinToString(" · ").ifEmpty {
                    item.source ?: "Stream"
                },
                style = MaterialTheme.typography.labelSmall,
                color = TextMuted,
                maxLines = 1,
            )
        }
    }
}

@Composable
fun Badge(label: String, tint: Color) {
    Surface(
        color = tint.copy(alpha = 0.16f),
        shape = RoundedCornerShape(6.dp),
    ) {
        Text(
            label,
            color = tint,
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
        )
    }
}

@Composable
fun StatPill(label: String, highlight: Color = SkyAccent) {
    Surface(
        color = SlateSurface,
        shape = RoundedCornerShape(999.dp),
    ) {
        Text(
            label,
            color = highlight,
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
        )
    }
}
