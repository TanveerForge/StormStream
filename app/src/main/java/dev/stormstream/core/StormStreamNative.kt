package dev.stormstream.core

/**
 * Thin JNI facade over the Rust `stormstream-core` shared library.
 * HTML DOM handles stay entirely inside Rust; only compact JSON batch
 * payloads cross the JNI boundary once per operation.
 */
object StormStreamNative {
    init {
        System.loadLibrary("stormstream_core")
    }

    external fun engineInfo(): String
    external fun validateManifest(manifestJson: String): String
    external fun inspectCapabilities(packageJson: String): String
    external fun validateRegistry(payloadJson: String): String
    external fun validateSettingsUpdate(
        manifestJson: String,
        incomingJson: String,
        currentJson: String,
    ): String

    external fun checkRequestTarget(url: String, domainsJson: String): String
    external fun checkAddress(ip: String): String
    external fun parseM3u8(playlist: String, baseUrl: String): String
    external fun parseMpd(xml: String, baseUrl: String): String
    external fun srtToVtt(srt: String): String
    external fun normalizeAndRank(batchesJson: String): String

    external fun runPlugin(
        packageJson: String,
        capability: String,
        argsJson: String,
        storeJson: String,
        httpBridge: HttpBridge?,
    ): String
}
