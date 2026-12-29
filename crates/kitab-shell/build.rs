// SPDX-License-Identifier: AGPL-3.0-or-later

//! Windows: embed the version block (packaging/windows/version-shell.rc) in
//! kitab_shell.dll.

fn main() {
    let ver = "../../packaging/windows/version-shell.rc";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ver}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let v = |k: &str| std::env::var(k).unwrap_or_else(|_| "0".into());
        let defines = [
            format!("KITAB_V1={}", v("CARGO_PKG_VERSION_MAJOR")),
            format!("KITAB_V2={}", v("CARGO_PKG_VERSION_MINOR")),
            format!("KITAB_V3={}", v("CARGO_PKG_VERSION_PATCH")),
            format!("KITAB_VERSION=\"{}\"", v("CARGO_PKG_VERSION")),
        ];
        // Not `compile`: that links into programs, and this crate is a DLL.
        embed_resource::compile_for_everything(ver, &defines)
            .manifest_required()
            .unwrap_or_else(|e| panic!("embedding the version failed: {e}"));
    }
}
