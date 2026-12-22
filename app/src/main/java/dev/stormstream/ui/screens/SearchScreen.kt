package dev.stormstream.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.stormstream.core.MediaItem
import dev.stormstream.ui.StormUiState
import dev.stormstream.ui.theme.IndigoAccent
import dev.stormstream.ui.theme.MintOk
import dev.stormstream.ui.theme.RoseDanger
import dev.stormstream.ui.theme.SkyAccent
import dev.stormstream.ui.theme.SlateSurface
import dev.stormstream.ui.theme.TextMuted

@Composable
fun SearchScreen(
    state: StormUiState,
    onQueryChange: (String) -> Unit,
    onRunSearch: () -> Unit,
    onTogglePlugin: (String) -> Unit,
    onItemClick: (MediaItem) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = state.searchQuery,
            onValueChange = onQueryChange,
            placeholder = { Text("Search across installed plugins…") },
            singleLine = true,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { onRunSearch() }),
            trailingIcon = {
                IconButton(onClick = onRunSearch) {
                    Icon(Icons.Rounded.Search, contentDescription = "Search")
                }
            },
        )

        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                FilterChip(
                    selected = state.searchFilterPluginIds.isEmpty(),
                    onClick = { onTogglePlugin("") },
                    label = { Text("All Plugins") },
                )
            }
            items(state.plugins) { plugin ->
                FilterChip(
                    selected = state.searchFilterPluginIds.contains(plugin.manifest.id),
                    onClick = { onTogglePlugin(plugin.manifest.id) },
                    label = { Text(plugin.manifest.name) },
                )
            }
        }

        state.searchResult?.let { res ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                StatPill("${res.items.size} results")
                StatPill("${res.duplicatesRemoved} deduped")
                StatPill("${"%.1f".format(res.totalMs)} ms", highlight = MintOk)
            }
        }

        if (state.searching) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = SkyAccent)
            }
        } else {
            val items = state.searchResult?.items.orEmpty()
            LazyColumn(
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(items) { item ->
                    SourceRowCard(item = item, onClick = { onItemClick(item) })
                }
                if (items.isEmpty()) {
                    item {
                        Text(
                            "No results found.",
                            color = TextMuted,
                            modifier = Modifier.padding(top = 28.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun SourceRowCard(item: MediaItem, onClick: () -> Unit) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = SlateSurface),
        shape = RoundedCornerShape(14.dp),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    item.title,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                item.source?.let { Badge(it, TextMuted) }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                item.quality?.let { Badge(it, SkyAccent) }
                item.format?.let { Badge(it.uppercase(), TextMuted) }
                item.codec?.let { Badge(it.uppercase(), TextMuted) }
                item.hdr?.let { Badge(it.uppercase(), IndigoAccent) }
                if (item.isLive == true) Badge("LIVE", RoseDanger)
                if (item.isDownload == true) Badge("DL", MintOk)
            }
            Text(
                item.url,
                style = MaterialTheme.typography.labelSmall,
                color = TextMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
