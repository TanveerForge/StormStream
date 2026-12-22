package dev.stormstream.ui.screens

import android.view.ViewGroup
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem as ExoMediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.PlayerView
import dev.stormstream.core.MediaItem
import dev.stormstream.ui.theme.SkyAccent
import dev.stormstream.ui.theme.TextMuted
import okhttp3.OkHttpClient

/**
 * Media3 ExoPlayer screen forwarding per-stream custom headers (e.g. Referer/Origin)
 * via OkHttpDataSource, with HLS/DASH/MP4 playback, subtitle tracks, speed controls,
 * and automatic watch-progress persistence on exit.
 */
@OptIn(UnstableApi::class)
@Composable
fun PlayerScreen(
    item: MediaItem,
    startPositionMs: Long = 0L,
    onClose: (positionMs: Long, durationMs: Long) -> Unit,
) {
    val context = LocalContext.current
    var speed by remember { mutableFloatStateOf(1.0f) }

    val exoPlayer = remember(item.url) {
        val okClient = OkHttpClient.Builder().build()
        val dataSourceFactory = OkHttpDataSource.Factory(okClient).apply {
            val hdrs = item.headers
            if (!hdrs.isNullOrEmpty()) {
                setDefaultRequestProperties(hdrs)
            }
        }
        val mediaSourceFactory = DefaultMediaSourceFactory(dataSourceFactory)
        val mime = when (item.format?.lowercase()) {
            "m3u8", "hls" -> MimeTypes.APPLICATION_M3U8
            "mpd", "dash" -> MimeTypes.APPLICATION_MPD
            "mp4" -> MimeTypes.VIDEO_MP4
            "mkv" -> MimeTypes.VIDEO_MATROSKA
            else -> null
        }
        val subtitles = item.subtitles.orEmpty().map { sub ->
            ExoMediaItem.SubtitleConfiguration.Builder(android.net.Uri.parse(sub.url))
                .setMimeType(
                    if (sub.url.endsWith(".srt", ignoreCase = true)) MimeTypes.APPLICATION_SUBRIP
                    else MimeTypes.TEXT_VTT,
                )
                .setLanguage(sub.lang)
                .setLabel(sub.label ?: sub.lang ?: "Subtitle")
                .build()
        }
        val exoItem = ExoMediaItem.Builder()
            .setUri(item.url)
            .apply {
                if (mime != null) setMimeType(mime)
                if (subtitles.isNotEmpty()) setSubtitleConfigurations(subtitles)
            }
            .build()

        ExoPlayer.Builder(context)
            .setMediaSourceFactory(mediaSourceFactory)
            .build()
            .apply {
                setMediaItem(exoItem)
                if (startPositionMs > 0L) seekTo(startPositionMs)
                prepare()
                playWhenReady = true
            }
    }

    DisposableEffect(exoPlayer) {
        onDispose {
            onClose(exoPlayer.currentPosition.coerceAtLeast(0L), exoPlayer.duration.coerceAtLeast(0L))
            exoPlayer.release()
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xCC0A0D14))
                .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.weight(1f)) {
                IconButton(onClick = {
                    onClose(exoPlayer.currentPosition.coerceAtLeast(0L), exoPlayer.duration.coerceAtLeast(0L))
                }) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Close player", tint = Color.White)
                }
                Column {
                    Text(item.title, color = Color.White, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    Text(
                        listOfNotNull(item.quality, item.format?.uppercase(), item.source).joinToString(" · "),
                        style = MaterialTheme.typography.labelSmall,
                        color = TextMuted,
                    )
                }
            }
            item.quality?.let { Badge(it, SkyAccent) }
        }

        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            AndroidView(
                factory = { ctx ->
                    PlayerView(ctx).apply {
                        layoutParams = ViewGroup.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT,
                        )
                        player = exoPlayer
                        useController = true
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF0E131E))
                .padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Speed", color = TextMuted, style = MaterialTheme.typography.labelMedium)
            listOf(0.75f, 1.0f, 1.25f, 1.5f, 2.0f).forEach { s ->
                FilterChip(
                    selected = speed == s,
                    onClick = {
                        speed = s
                        exoPlayer.playbackParameters = PlaybackParameters(s)
                    },
                    label = { Text("${s}x") },
                )
            }
        }
    }
}
