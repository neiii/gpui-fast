#![allow(clippy::disallowed_methods, reason = "build scripts are exempt")]

// FAIM: the resources lie beside the crate, outside this manifest's directory.
fn main() {
    println!("cargo::rerun-if-changed=build.rs");

    // fast: windows-manifest-provided-by-host skips it for a host that embeds the manifest itself.

    #[cfg(all(
        feature = "windows-manifest",
        not(feature = "windows-manifest-provided-by-host")
    ))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!(
            "cargo::rerun-if-changed=../../crates/gpui_platform_windows/resources/gpui.manifest.xml"
        );
        println!("cargo::rerun-if-changed=../../crates/gpui_platform_windows/resources/gpui.rc");
        embed_resource::compile(
            "../../crates/gpui_platform_windows/resources/gpui.rc",
            embed_resource::ParamsIncludeDirs(["../../crates/gpui_platform_windows/resources"]),
        )
        .manifest_required()
        .unwrap();
    }
}
