//! The boundary between Stilla and an installed plugin (doc 03 "Native
//! ABI"): a shared library exporting one [`PluginMod`] root module, checked
//! for layout by `abi_stable` when it is loaded. Only JSON strings cross it;
//! the host wraps a plugin's contributions (mount providers, metadata
//! providers, downloaders) into the same traits built-in plugins implement.
//!
//! Calls are synchronous: the host runs each one on a worker thread, so a
//! plugin can block on network or a child process (yt-dlp) without any
//! async runtime crossing the boundary.

use abi_stable::{
    StableAbi, declare_root_module_statics,
    library::RootModule,
    package_version_strings,
    sabi_types::VersionStrings,
    std_types::{RResult, RStr, RString},
};

pub mod wire;

/// Bumped when [`PluginMod`] or the JSON in [`wire`] changes incompatibly.
pub const ABI_VERSION: u32 = 1;

/// The symbols a plugin exports.
#[repr(C)]
#[derive(StableAbi)]
#[sabi(kind(Prefix(prefix_ref = PluginModRef)))]
#[sabi(missing_field(panic))]
pub struct PluginMod {
    pub abi_version: extern "C" fn() -> u32,
    /// [`wire::NativeManifest`] as JSON.
    pub manifest: extern "C" fn() -> RString,
    /// Run `method` (`mount.list`, `mount.open`, `meta.search`, …) on
    /// `contribution` with JSON `input`; JSON out, or an error message.
    #[sabi(last_prefix_field)]
    pub call: extern "C" fn(
        contribution: RStr<'_>,
        method: RStr<'_>,
        input: RStr<'_>,
    ) -> RResult<RString, RString>,
}

impl RootModule for PluginModRef {
    declare_root_module_statics! {PluginModRef}
    const BASE_NAME: &'static str = "stilla_plugin";
    const NAME: &'static str = "stilla_plugin";
    const VERSION_STRINGS: VersionStrings = package_version_strings!();
}
