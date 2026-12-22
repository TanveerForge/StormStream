# Keep JNI entrypoints and callback class used by Rust stormstream-core
-keep class dev.stormstream.core.StormStreamNative { *; }
-keep class dev.stormstream.core.HttpBridge { *; }
-keep class dev.stormstream.core.** { *; }
