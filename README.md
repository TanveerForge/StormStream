# StormStream (Android)

A **Kotlin + Jetpack Compose** Android streaming test app with a **Rust (`stormstream-core`)** runtime core and embedded **QuickJS** engine — built to test all [`StreamPluginEngine`](https://github.com/TanveerForge/StreamPluginEngine) capabilities directly on-device (`home`, `search`, `getDetails`, `getEpisodes`, `sources`, `test`, settings, repos/collections, traces, and playback).

*(The earlier Node.js web prototype is preserved on the `web-prototype` branch.)*

## Architecture

| Layer | Technology | Responsibilities |
| --- | --- | --- |
| **UI & App** | Kotlin + Jetpack Compose + Material 3 + Media3 ExoPlayer | **Home** (hero + carousels + Continue Watching), **Search** (cross-plugin filter chips + dedup stats), **Details** (metadata, episodes, source picker, external player), **Player** (HLS/DASH/MP4, custom `headers` via `OkHttpDataSource`, subtitles, speed, resume), **Plugins & Tester Lab** (capability runner, trace/log viewer, `visibleWhen` settings, repo/collection validator) |
| **Network Transport** | OkHttp (Kotlin) | Uses Android system TLS, VPN, proxy, and DNS while enforcing Rust SSRF/IP/domain policy on **every DNS lookup and every redirect hop** |
| **Core Runtime** | Rust (`rust/stormstream-core`) | Embedded **QuickJS** (`rquickjs`), zero-copy **HTML5 handle slab** (`scraper` / `html5ever`), HLS/DASH/SRT→VTT parsers (`quick-xml`), native **crypto** (SHA-256, HMAC-SHA-256, PBKDF2, AES-CBC/CTR, Base64), SSRF/IP/domain policy, manifest/registry/collection validation, quota-enforced store, result normalization/dedup/ranking, compat adapters, and execution traces |
| **Bridge** | Plain JNI + JSON batch boundary | HTML handles remain inside Rust; compact JSON payloads cross JNI once per call (`arm64-v8a` + `x86_64`) |

## Project Layout

```
StormStream/
├── app/
│   ├── build.gradle.kts
│   └── src/main/
│       ├── assets/plugins/          # Bundled offline apiVersion 2 demo plugins (demo.cinema, demo.docs)
│       └── java/dev/stormstream/
│           ├── MainActivity.kt      # Compose navigation shell
│           ├── core/                # StormStreamNative (JNI), HttpBridge (OkHttp), Models, PluginRepository
│           └── ui/                  # Theme, MainViewModel, Home/Search/Details/Player/PluginsLab screens
├── rust/stormstream-core/
│   ├── Cargo.toml
│   ├── src/                         # sandbox, html, media, crypto, policy, manifest, registry, store, results, trace, jni_bridge
│   └── tests/conformance.rs         # Runs all 9 StreamPluginEngine JSON conformance suites + QuickJS plugin tests
└── .github/workflows/
    └── android.yml                  # Rust tests + cargo-ndk (.so) + Gradle assembleDebug → StormStream-debug.apk
```

## Download Test APK

Every push to `main` builds **`StormStream-debug.apk`** (`arm64-v8a` + `x86_64`) in GitHub Actions and uploads it under **Actions → Android Build → Artifacts → `StormStream-debug-apk`**.

## Local Build

```bash
# 1. Run Rust conformance tests (with StreamPluginEngine checked out alongside StormStream)
cd rust/stormstream-core
cargo test

# 2. Cross-compile Rust library for Android
cargo ndk -t arm64-v8a -t x86_64 -o ../../app/src/main/jniLibs build --release

# 3. Build Android APK
cd ../..
gradle assembleDebug
```

## Scope & License

StormStream bundles offline sample plugins and intentionally excludes DRM bypass, anti-bot/CAPTCHA evasion, challenge browsers, and site-specific scrapers.

MIT © 2026 TanveerForge / StormStream contributors
