//! Writing an installed plugin (doc 03): implement [`NativePlugin`] (or just
//! [`Mounts`] for a mount provider), then `stilla_plugin!(MyPlugin)` in a
//! `cdylib` crate that also depends on `abi_stable = "0.11"` (the export
//! attribute names it directly). Build with `cargo build --release`, and put the `.so`
//! with a `plugin.toml` in `<data_dir>/plugins/<id>/` (or upload a
//! `.tar.gz` in Admin → Plugins).
//!
//! Calls are plain blocking functions: the host runs each on a worker
//! thread. [`http_get`] fetches with Stilla's User-Agent and refuses
//! addresses inside the server's own network.

pub use abi_stable;
pub use serde_json;
pub use stilla_plugin_abi as abi;
pub use stilla_plugin_abi::wire::{MountEntry, MountFile, MountInfo, MountRequest, NativeManifest};

use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use serde_json::Value;

pub type Result<T> = std::result::Result<T, String>;

pub trait NativePlugin: Send + Sync + 'static {
    fn manifest(&self) -> NativeManifest;
    /// Answer `method` for one of the plugin's contributions.
    fn call(&self, contribution: &str, method: &str, input: Value) -> Result<Value>;
}

/// A mount provider: a folder whose contents come from somewhere else.
pub trait Mounts: Send + Sync + 'static {
    fn list(&self, contribution: &str, req: MountRequest) -> Result<Vec<MountEntry>>;
    fn open(&self, contribution: &str, req: MountRequest) -> Result<MountFile>;
}

/// The usual `call` for a plugin that only provides mounts.
pub fn call_mounts(
    m: &dyn Mounts,
    contribution: &str,
    method: &str,
    input: Value,
) -> Result<Value> {
    let req: MountRequest = serde_json::from_value(input).map_err(|e| format!("bad input: {e}"))?;
    let out = match method {
        "mount.list" => serde_json::to_value(m.list(contribution, req)?),
        "mount.open" => serde_json::to_value(m.open(contribution, req)?),
        other => return Err(format!("unknown method {other}")),
    };
    out.map_err(|e| e.to_string())
}

/// What services see: the software, not the person.
pub const USER_AGENT: &str =
    "Stilla plugin (self-hosted media server; https://github.com/stilla-app)";

fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])
        }
        IpAddr::V6(v) => {
            v.is_loopback()
                || v.is_unspecified()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped().is_some_and(|m| private(IpAddr::V4(m)))
        }
    }
}

/// Refuse URLs that point inside the server's network (a feed URL comes from
/// whoever wrote the `.mount` file). `STILLA_DOWNLOADS_ALLOW_PRIVATE=1`
/// allows them (tests, a home server reading a LAN feed).
pub fn check_url(url: &str) -> Result<()> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("only http(s) links")?;
    if std::env::var("STILLA_DOWNLOADS_ALLOW_PRIVATE").is_ok_and(|v| v == "1") {
        return Ok(());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => (h, p.parse().unwrap_or(443)),
        _ => (host_port, 443),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("{host}: {e}"))?;
    for a in addrs {
        if private(a.ip()) {
            return Err(format!("{host} is inside the server's network"));
        }
    }
    Ok(())
}

/// GET a URL as text (redirects followed and each one checked).
pub fn http_get(url: &str) -> Result<String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .redirects(0)
        .user_agent(USER_AGENT)
        .build();
    let mut url = url.to_string();
    for _ in 0..6 {
        check_url(&url)?;
        let res = match agent.get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) if (300..400).contains(&code) => r,
            Err(ureq::Error::Status(code, _)) => return Err(format!("{url} answered {code}")),
            Err(e) => return Err(format!("network: {e}")),
        };
        if (300..400).contains(&res.status()) {
            let to = res
                .header("location")
                .ok_or("redirect without a location")?;
            url = if to.starts_with("http") {
                to.to_string()
            } else {
                let base = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
                format!("{base}{to}")
            };
            continue;
        }
        let mut out = String::new();
        std::io::Read::read_to_string(&mut res.into_reader().take(32 << 20), &mut out)
            .map_err(|e| e.to_string())?;
        return Ok(out);
    }
    Err("too many redirects".into())
}

use std::io::Read as _;

/// Export a plugin: `stilla_plugin!(MyPlugin)` where `MyPlugin: NativePlugin + Default`.
#[macro_export]
macro_rules! stilla_plugin {
    ($ty:ty) => {
        static __STILLA_PLUGIN: ::std::sync::OnceLock<$ty> = ::std::sync::OnceLock::new();
        fn __stilla_plugin() -> &'static $ty {
            __STILLA_PLUGIN.get_or_init(<$ty as ::std::default::Default>::default)
        }
        extern "C" fn __stilla_abi_version() -> u32 {
            $crate::abi::ABI_VERSION
        }
        extern "C" fn __stilla_manifest() -> $crate::abi_stable::std_types::RString {
            let m = $crate::NativePlugin::manifest(__stilla_plugin());
            $crate::serde_json::to_string(&m).unwrap_or_default().into()
        }
        extern "C" fn __stilla_call(
            contribution: $crate::abi_stable::std_types::RStr<'_>,
            method: $crate::abi_stable::std_types::RStr<'_>,
            input: $crate::abi_stable::std_types::RStr<'_>,
        ) -> $crate::abi_stable::std_types::RResult<
            $crate::abi_stable::std_types::RString,
            $crate::abi_stable::std_types::RString,
        > {
            use $crate::abi_stable::std_types::RResult;
            // A panic must not cross the boundary.
            let out = ::std::panic::catch_unwind(|| {
                let input: $crate::serde_json::Value = $crate::serde_json::from_str(input.as_str())
                    .map_err(|e| format!("bad JSON: {e}"))?;
                $crate::NativePlugin::call(
                    __stilla_plugin(),
                    contribution.as_str(),
                    method.as_str(),
                    input,
                )
            });
            match out {
                Ok(Ok(v)) => RResult::ROk(v.to_string().into()),
                Ok(Err(e)) => RResult::RErr(e.into()),
                Err(_) => RResult::RErr("the plugin panicked".into()),
            }
        }
        #[$crate::abi_stable::export_root_module]
        pub fn __stilla_root_module() -> $crate::abi::PluginModRef {
            use $crate::abi_stable::prefix_type::PrefixTypeTrait;
            $crate::abi::PluginMod {
                abi_version: __stilla_abi_version,
                manifest: __stilla_manifest,
                call: __stilla_call,
            }
            .leak_into_prefix()
        }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn private_addresses_are_refused() {
        assert!(super::check_url("http://127.0.0.1/feed").is_err());
        assert!(super::check_url("http://10.1.2.3:8080/feed").is_err());
        assert!(super::check_url("http://[::1]/x").is_err());
        assert!(super::check_url("ftp://example.com").is_err());
    }
}
