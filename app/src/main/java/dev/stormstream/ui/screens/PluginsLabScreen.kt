package dev.stormstream.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.stormstream.core.InstalledPlugin
import dev.stormstream.core.PluginSettingSpec
import dev.stormstream.ui.StormUiState
import dev.stormstream.ui.theme.IndigoAccent
import dev.stormstream.ui.theme.MintOk
import dev.stormstream.ui.theme.RoseDanger
import dev.stormstream.ui.theme.SkyAccent
import dev.stormstream.ui.theme.SlateElevated
import dev.stormstream.ui.theme.SlateSurface
import dev.stormstream.ui.theme.TextMuted
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

/**
 * SkyStream-style Extensions + Tester Lab screen:
 * - Installed plugin cards with API version, domains, capabilities
 * - One-tap capability runner (home/search/sources/getDetails/getEpisodes/test)
 * - Live Rust ExecutionTrace + console log viewer
 * - Auto-generated Settings forms honoring `mirrors`, numeric bounds, `group`, and `visibleWhen`
 * - Repository / Collection URL & offline JSON validator
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PluginsLabScreen(
    state: StormUiState,
    onRunCapability: (InstalledPlugin, String, String) -> Unit,
    onSaveSettings: (InstalledPlugin, Map<String, JsonElement>) -> Unit,
    onValidateRepoUrl: (String) -> Unit,
    onValidateRepoJson: (String) -> Unit,
) {
    var testerQuery by remember { mutableStateOf("") }
    var repoUrl by remember { mutableStateOf("") }
    var expandedSettingsId by remember { mutableStateOf<String?>(null) }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item {
            Column {
                Text(
                    "Plugins & Tester Lab",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    "Embedded QuickJS · Zero-copy HTML handles in Rust · OkHttp SSRF firewall",
                    style = MaterialTheme.typography.bodySmall,
                    color = TextMuted,
                )
            }
        }

        item {
            OutlinedTextField(
                value = testerQuery,
                onValueChange = { testerQuery = it },
                label = { Text("Optional test argument (e.g. Horizon or hor-1)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(12.dp),
            )
        }

        state.lastTesterOutput?.let { out ->
            item {
                Card(
                    colors = CardDefaults.cardColors(containerColor = SlateElevated),
                    shape = RoundedCornerShape(14.dp),
                ) {
                    Column(
                        modifier = Modifier.padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(state.lastTesterLabel ?: "Last Run", fontWeight = FontWeight.Bold)
                            Badge(
                                if (out.success) "OK" else "FAIL",
                                if (out.success) MintOk else RoseDanger,
                            )
                        }
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            StatPill("${"%.2f".format(out.trace.durationMs)} ms", MintOk)
                            StatPill("HTML p:${out.trace.htmlParses} s:${out.trace.htmlSelects} e:${out.trace.htmlExtracts}")
                            StatPill("HTTP ${out.trace.httpRequests} (${out.trace.httpBytes}B)")
                            if (out.trace.blockedDomains > 0) {
                                StatPill("Blocked ${out.trace.blockedDomains}", RoseDanger)
                            }
                        }
                        if (out.logs.isNotEmpty()) {
                            Text("Logs:", style = MaterialTheme.typography.labelMedium, color = SkyAccent)
                            Text(
                                out.logs.joinToString("\n"),
                                fontFamily = FontFamily.Monospace,
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                        out.error?.let {
                            Text(it, color = RoseDanger, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
                        }
                        out.value?.let {
                            Text(
                                it.toString().take(1200),
                                fontFamily = FontFamily.Monospace,
                                style = MaterialTheme.typography.labelSmall,
                                color = TextMuted,
                            )
                        }
                    }
                }
            }
        }

        items(state.plugins, key = { it.manifest.id }) { plugin ->
            Card(
                colors = CardDefaults.cardColors(containerColor = SlateSurface),
                shape = RoundedCornerShape(16.dp),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(plugin.manifest.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                            Text("${plugin.manifest.id} · v${plugin.manifest.version}", style = MaterialTheme.typography.bodySmall, color = TextMuted)
                        }
                        Badge("API v${plugin.manifest.apiVersion}", IndigoAccent)
                    }
                    plugin.manifest.description?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = TextMuted)
                    }
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        plugin.capabilities.forEach { cap ->
                            OutlinedButton(
                                onClick = { onRunCapability(plugin, cap, testerQuery) },
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            ) {
                                Text("$cap()", style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    }

                    if (plugin.manifest.settings.isNotEmpty()) {
                        HorizontalDivider()
                        val expanded = expandedSettingsId == plugin.manifest.id
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text("Settings (${plugin.manifest.settings.size})", fontWeight = FontWeight.SemiBold)
                            OutlinedButton(onClick = {
                                expandedSettingsId = if (expanded) null else plugin.manifest.id
                            }) {
                                Text(if (expanded) "Hide" else "Configure")
                            }
                        }
                        if (expanded) {
                            PluginSettingsEditor(
                                plugin = plugin,
                                onSave = { values -> onSaveSettings(plugin, values) },
                            )
                        }
                    }
                }
            }
        }

        item {
            Card(
                colors = CardDefaults.cardColors(containerColor = SlateSurface),
                shape = RoundedCornerShape(16.dp),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("Repositories & Collections", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                    OutlinedTextField(
                        value = repoUrl,
                        onValueChange = { repoUrl = it },
                        label = { Text("https://example.com/registry.json") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(
                            onClick = { if (repoUrl.isNotBlank()) onValidateRepoUrl(repoUrl) },
                            colors = ButtonDefaults.buttonColors(containerColor = SkyAccent),
                        ) {
                            Text("Fetch & Validate")
                        }
                        OutlinedButton(onClick = {
                            onValidateRepoJson(
                                """{"format":"stream-plugin-engine-collection","version":1,"name":"StormStream Sample Hub","repositories":["https://plugins.example.com/registry.json"]}""",
                            )
                        }) {
                            Text("Test Collection")
                        }
                    }
                    state.registryReport?.let { rep ->
                        Text(
                            rep,
                            fontFamily = FontFamily.Monospace,
                            style = MaterialTheme.typography.labelSmall,
                            color = TextMuted,
                        )
                    }
                }
            }
        }
    }
}

private fun isSettingVisible(
    spec: PluginSettingSpec,
    all: List<PluginSettingSpec>,
    draft: Map<String, JsonElement>,
    visiting: MutableSet<String> = mutableSetOf(),
): Boolean {
    val vw = spec.visibleWhen ?: return true
    if (!visiting.add(spec.key)) return false
    val parent = all.firstOrNull { it.key == vw.key } ?: return false
    if (!isSettingVisible(parent, all, draft, visiting)) return false
    val curVal = draft[parent.key] ?: parent.default
    return curVal == vw.equals
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PluginSettingsEditor(
    plugin: InstalledPlugin,
    onSave: (Map<String, JsonElement>) -> Unit,
) {
    val draft = remember(plugin.manifest.id, plugin.storeValues) {
        mutableStateMapOf<String, JsonElement>().apply {
            plugin.manifest.settings.forEach { spec ->
                val v = plugin.storeValues[spec.key] ?: spec.default
                if (v != null) put(spec.key, v)
            }
        }
    }

    val visibleSpecs = plugin.manifest.settings.filter {
        isSettingVisible(it, plugin.manifest.settings, draft)
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        visibleSpecs.forEach { spec ->
            when (spec.type) {
                "boolean" -> {
                    val checked = draft[spec.key]?.jsonPrimitive?.booleanOrNull == true
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(spec.label ?: spec.key, fontWeight = FontWeight.Medium)
                            spec.description?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = TextMuted) }
                        }
                        Switch(
                            checked = checked,
                            onCheckedChange = { draft[spec.key] = JsonPrimitive(it) },
                        )
                    }
                }
                "select", "mirror" -> {
                    val options = if (spec.type == "mirror") plugin.manifest.mirrors else spec.options.orEmpty()
                    var menuOpen by remember { mutableStateOf(false) }
                    val current = draft[spec.key]?.jsonPrimitive?.contentOrNull ?: options.firstOrNull().orEmpty()
                    ExposedDropdownMenuBox(
                        expanded = menuOpen,
                        onExpandedChange = { menuOpen = !menuOpen },
                    ) {
                        OutlinedTextField(
                            value = current,
                            onValueChange = {},
                            readOnly = true,
                            label = { Text(spec.label ?: spec.key) },
                            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = menuOpen) },
                            modifier = Modifier
                                .menuAnchor(MenuAnchorType.PrimaryNotEditable)
                                .fillMaxWidth(),
                        )
                        ExposedDropdownMenu(
                            expanded = menuOpen,
                            onDismissRequest = { menuOpen = false },
                        ) {
                            options.forEach { opt ->
                                DropdownMenuItem(
                                    text = { Text(opt) },
                                    onClick = {
                                        draft[spec.key] = JsonPrimitive(opt)
                                        menuOpen = false
                                    },
                                )
                            }
                        }
                    }
                }
                "number" -> {
                    val curText = draft[spec.key]?.jsonPrimitive?.contentOrNull.orEmpty()
                    OutlinedTextField(
                        value = curText,
                        onValueChange = { txt ->
                            val parsed = txt.toDoubleOrNull()
                            if (parsed != null) {
                                draft[spec.key] = if (parsed % 1.0 == 0.0) JsonPrimitive(parsed.toLong()) else JsonPrimitive(parsed)
                            } else if (txt.isEmpty()) {
                                draft.remove(spec.key)
                            }
                        },
                        label = {
                            val bounds = listOfNotNull(spec.min?.let { "min $it" }, spec.max?.let { "max $it" }).joinToString(", ")
                            Text(if (bounds.isNotEmpty()) "${spec.label ?: spec.key} ($bounds)" else (spec.label ?: spec.key))
                        },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                else -> {
                    OutlinedTextField(
                        value = draft[spec.key]?.jsonPrimitive?.contentOrNull.orEmpty(),
                        onValueChange = { draft[spec.key] = JsonPrimitive(it) },
                        label = { Text(spec.label ?: spec.key) },
                        placeholder = spec.placeholder?.let { { Text(it) } },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
        Spacer(Modifier.height(4.dp))
        Button(
            onClick = { onSave(draft.toMap()) },
            colors = ButtonDefaults.buttonColors(containerColor = SkyAccent),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Save Settings")
        }
    }
}
