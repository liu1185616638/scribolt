fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=resources/windows/app.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let _ = embed_resource::compile("resources/windows/app.rc", embed_resource::NONE)
            .manifest_optional();
    }
}
