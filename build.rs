fn main() {
    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource
            .set_icon("assets/winc.ico")
            .set_manifest_file("app.manifest")
            .set("ProductName", "WinC")
            .set("FileDescription", "WinC 快速解压工具")
            .set("LegalCopyright", "WinC")
            .set("OriginalFilename", "winc.exe");
        resource
            .compile()
            .expect("failed to compile Windows resources");
    }
}
