pub mod crypto;
pub mod html;
pub mod manifest;
pub mod media;
pub mod policy;
pub mod registry;
pub mod results;
pub mod sandbox;
pub mod store;
pub mod trace;

#[cfg(target_os = "android")]
mod jni_bridge;

pub const CORE_NAME: &str = "stormstream-core";
pub const CORE_VERSION: &str = "0.1.0";
