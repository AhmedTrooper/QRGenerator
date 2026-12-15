fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    {
        let rc_path = "resources/windows/app.rc";
        let icon_path = "assets/icons/qrgenerator.ico";
        println!("cargo:rerun-if-changed={rc_path}");
        println!("cargo:rerun-if-changed={icon_path}");

        embed_resource::compile(rc_path, embed_resource::ParamsIncludeDirs(["assets/icons"]))
            .manifest_required()
            .expect("Failed to embed Windows application icon resource");
    }
}
