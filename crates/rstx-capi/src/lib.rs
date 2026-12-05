// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stable C ABI of rstx (`librstx`, `rstx.h`).
//!
//! **Stub**: only version queries exist so far. The full API (opaque
//! handles, node navigation by `(document, node id)`, bulk serialization,
//! rendering, callbacks) is still to come. Rules every function follows:
//!
//! * no structs passed or returned by value; only fixed-width integers,
//!   `size_t` and pointers;
//! * strings are UTF-8 `(const char *ptr, size_t len)` pairs;
//! * every callback receives a `void *user_data` first;
//! * no panic crosses the boundary (each body runs in `catch_unwind`, and the
//!   `release-capi` profile aborts on panic as a backstop).
//!
//! Build and install with cargo-c:
//! `cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local`.

/// ABI revision, incremented on every incompatible ABI change.
///
/// The SONAME follows semver as cargo-c sets it: `librstx.so.0.<minor>` before
/// 1.0 (every 0.x release may break the ABI), `librstx.so.<major>` from 1.0 on.
pub const RSTX_ABI_VERSION: u32 = 1;

/// Returns the library version packed as `major << 16 | minor << 8 | patch`.
#[unsafe(no_mangle)]
pub extern "C" fn rstx_version() -> u32 {
    let part = |s: &str| s.parse::<u32>().unwrap_or(0) & 0xff;
    (part(env!("CARGO_PKG_VERSION_MAJOR")) << 16)
        | (part(env!("CARGO_PKG_VERSION_MINOR")) << 8)
        | part(env!("CARGO_PKG_VERSION_PATCH"))
}

/// Returns the ABI version (see `RSTX_ABI_VERSION`). Bindings loaded at run
/// time, such as the Python package, check this before using the library.
#[unsafe(no_mangle)]
pub extern "C" fn rstx_abi_version() -> u32 {
    RSTX_ABI_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(rstx_abi_version(), RSTX_ABI_VERSION);
        let major: u32 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
        assert_eq!(rstx_version() >> 16, major);
    }
}
