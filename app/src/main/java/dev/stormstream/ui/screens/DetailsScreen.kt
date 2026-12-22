package dev.stormstream.ui.screens

import android.content.Intent
import android.net.Uri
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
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
fun DetailsScreen(
    state: StormUiState,
    onBack: () -> Unit,
    onPlay: (MediaItem) -> Unit,
) {
    val item = state.selectedItem ?: return
    val context = LocalContext.current

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(
                        Brush.verticalGradient(listOf(Color(0xFF162742), Color(0xFF0A0D14))),
                    )
                    .padding(16.dp),
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back")
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        item.quality?.let { Badge(it, SkyAccent) }
                        item.format?.let { Badge(it.uppercase(), TextMuted) }
                        item.hdr?.let { Badge(it.uppercase(), IndigoAccent) }
                        if (item.isLive == true) Badge("LIVE", RoseDanger)
                    }
                    Text(
                        item.title,
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        item.description ?: "Stream discovered from ${item.source ?: item.pluginId}.",
                        color = TextMuted,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(
                            onClick = { onPlay(state.sourceItems.firstOrNull() ?: item) },
                            colors = ButtonDefaults.buttonColors(containerColor = SkyAccent),
                        ) {
                            Icon(Icons.Rounded.PlayArrow, contentDescription = null)
                            Spacer(Modifier.width(6.dp))
                            Text("Play Stream")
                        }
                        OutlinedButton(onClick = {
                            runCatching {
                                val intent = Intent(Intent.ACTION_VIEW).apply {
                                    setDataAndType(Uri.parse(item.url), "video/*")
                                }
                                context.startActivity(intent)
                            }
                        }) {
                            Icon(Icons.Rounded.OpenInNew, contentDescription = null)
                            Spacer(Modifier.width(6.dp))
                            Text("External")
                        }
                    }
                }
            }
        }

        if (state.detailsLoading) {
            item {
                Box(Modifier.fillMaxWidth().padding(20.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = SkyAccent)
                }
            }
        }

        if (state.episodesItems.isNotEmpty()) {
            item { SectionTitle("Episodes (${state.episodesItems.size})") }
            items(state.episodesItems) { ep ->
                Card(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .clickable { onPlay(ep) },
                    colors = CardDefaults.cardColors(containerColor = SlateSurface),
                    shape = RoundedCornerShape(14.dp),
                ) {
                    Row(
                        modifier = Modifier.padding(14.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(ep.title, fontWeight = FontWeight.SemiBold)
                            Text(
                                listOfNotNull(ep.quality, ep.format?.uppercase()).joinToString(" · "),
                                style = MaterialTheme.typography.bodySmall,
                                color = TextMuted,
                            )
                        }
                        Icon(Icons.Rounded.PlayArrow, contentDescription = "Play", tint = SkyAccent)
                    }
                }
            }
        }

        item { SectionTitle("Available Sources (${state.sourceItems.size})") }
        items(state.sourceItems) { src ->
            Card(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .clickable { onPlay(src) },
                colors = CardDefaults.cardColors(containerColor = SlateSurface),
                shape = RoundedCornerShape(14.dp),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(src.source ?: src.pluginId, fontWeight = FontWeight.SemiBold)
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            src.quality?.let { Badge(it, SkyAccent) }
                            src.codec?.let { Badge(it.uppercase(), TextMuted) }
                            src.bitrate?.let { Badge("${it / 1_000_000} Mbps", MintOk) }
                        }
                    }
                    Text(src.url, style = MaterialTheme.typography.labelSmall, color = TextMuted)
                    if (!src.headers.isNullOrEmpty()) {
                        Text(
                            "Headers: ${src.headers.entries.joinToString { "${it.key}=${it.value}" }}",
                            style = MaterialTheme.typography.labelSmall,
                            color = IndigoAccent,
                        )
                    }
                }
            }
        }
    }
}
