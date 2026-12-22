package dev.stormstream.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.Dns
import okhttp3.MediaType.Companion.toMediaTypeOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.net.InetAddress
import java.util.concurrent.TimeUnit

@Serializable
private data class BridgeRequest(
    val method: String = "GET",
    val url: String,
    val headers: Map<String, String> = emptyMap(),
    val body: String? = null,
)

@Serializable
private data class BridgeResponseValue(
    val status: Int,
    val url: String,
    val headers: Map<String, String>,
    val body: String,
)

@Serializable
private data class BridgeEnvelope(
    val ok: Boolean,
    val value: BridgeResponseValue? = null,
    val error: String? = null,
)

/**
 * OkHttp transport invoked by Rust `stormstream-core` when a QuickJS plugin calls `context.http`.
 * Keeps Android system TLS/VPN/proxy support while enforcing Rust SSRF/IP/domain policy on
 * EVERY DNS lookup and EVERY redirect hop (max 5 redirects, 2 MiB body cap).
 */
class HttpBridge(
    private val allowedDomainsJson: String,
    private val maxBodyBytes: Long = 2L * 1024L * 1024L,
    private val maxRedirects: Int = 5,
) {
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }

    private val policyDns = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> {
            val resolved = Dns.SYSTEM.lookup(hostname)
            for (addr in resolved) {
                val ip = addr.hostAddress ?: continue
                val decision = json.parseToJsonElement(StormStreamNative.checkAddress(ip)) as? JsonObject
                val allowed = decision?.get("allowed")?.jsonPrimitive?.booleanOrNull == true
                if (!allowed) {
                    throw IOException("HTTP_BLOCKED_ADDRESS: Blocked non-public IP $ip for $hostname")
                }
            }
            return resolved
        }
    }

    private val client: OkHttpClient = OkHttpClient.Builder()
        .dns(policyDns)
        .followRedirects(false)
        .followSslRedirects(false)
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .build()

    @Suppress("unused") // Invoked from Rust via JNI
    fun execute(requestJson: String): String {
        return try {
            val req = json.decodeFromString<BridgeRequest>(requestJson)
            var currentUrl = req.url
            var currentMethod = req.method.uppercase()
            var currentBody = req.body

            for (hop in 0..maxRedirects) {
                val decision = json.parseToJsonElement(
                    StormStreamNative.checkRequestTarget(currentUrl, allowedDomainsJson),
                ) as? JsonObject
                if (decision?.get("allowed")?.jsonPrimitive?.booleanOrNull != true) {
                    val reason = decision?.get("reason")?.jsonPrimitive?.content ?: "Blocked by policy"
                    return json.encodeToString(BridgeEnvelope(ok = false, error = reason))
                }

                val builder = Request.Builder().url(currentUrl)
                for ((k, v) in req.headers) {
                    if (!k.equals("Host", ignoreCase = true) && !k.equals("Content-Length", ignoreCase = true)) {
                        builder.header(k, v)
                    }
                }
                when (currentMethod) {
                    "POST", "PUT", "PATCH" -> {
                        val contentType = req.headers.entries
                            .firstOrNull { it.key.equals("Content-Type", ignoreCase = true) }
                            ?.value ?: "text/plain; charset=utf-8"
                        builder.method(currentMethod, (currentBody ?: "").toRequestBody(contentType.toMediaTypeOrNull()))
                    }
                    "HEAD" -> builder.head()
                    else -> builder.get()
                }

                client.newCall(builder.build()).execute().use { resp ->
                    if (resp.code in listOf(301, 302, 303, 307, 308)) {
                        val loc = resp.header("Location")
                            ?: return json.encodeToString(BridgeEnvelope(ok = false, error = "Redirect missing Location"))
                        val resolved = resp.request.url.resolve(loc)?.toString()
                            ?: return json.encodeToString(BridgeEnvelope(ok = false, error = "Invalid redirect URL"))
                        currentUrl = resolved
                        if (resp.code == 303) {
                            currentMethod = "GET"
                            currentBody = null
                        }
                        return@use
                    }

                    val bodyBytes = resp.body?.source()?.let { src ->
                        src.request(maxBodyBytes + 1)
                        val len = minOf(src.buffer.size, maxBodyBytes)
                        if (src.buffer.size > maxBodyBytes) {
                            throw IOException("HTTP_RESPONSE_TOO_LARGE: Exceeded $maxBodyBytes bytes")
                        }
                        src.buffer.readByteArray(len)
                    } ?: ByteArray(0)

                    val headersOut = buildMap<String, String> {
                        for (name in resp.headers.names()) {
                            put(name.lowercase(), resp.headers.values(name).joinToString(", "))
                        }
                    }

                    return json.encodeToString(
                        BridgeEnvelope(
                            ok = true,
                            value = BridgeResponseValue(
                                status = resp.code,
                                url = resp.request.url.toString(),
                                headers = headersOut,
                                body = String(bodyBytes, Charsets.UTF_8),
                            ),
                        ),
                    )
                }
            }
            json.encodeToString(BridgeEnvelope(ok = false, error = "Too many redirects"))
        } catch (t: Throwable) {
            json.encodeToString(BridgeEnvelope(ok = false, error = t.message ?: t.javaClass.simpleName))
        }
    }
}
