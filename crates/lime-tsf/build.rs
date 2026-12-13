//! Embeds the profile icon into every artifact of this crate.
//!
//! `compile_for_everything` rather than `compile`: plain `compile` links the
//! resource into binaries only, which leaves the cdylib (the DLL users get)
//! without an icon.

fn main() {
    println!("cargo:rerun-if-changed=resources/limee.rc");
    println!("cargo:rerun-if-changed=assets/limee.ico");
    embed_resource::compile_for_everything("resources/limee.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
