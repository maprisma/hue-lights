fn main() {
    #[cfg(target_os = "windows")]
    {
        // Only embed Win32 icon resource for the workspace build once assets exist.
        if std::path::Path::new("assets/app_icon.ico").is_file() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/app_icon.ico");
            res.set("ProductName", "Maprisma Lights");
            res.set("FileDescription", "Maprisma Lights");
            res.set("LegalCopyright", "MIT License - Uwe Bruckhaus");
            if let Err(e) = res.compile() {
                panic!("failed to compile Windows resource: {e}");
            }
        }
    }
}
