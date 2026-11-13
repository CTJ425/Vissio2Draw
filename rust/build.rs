fn main() {
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/app_icon.ico");
            res.set("ProductName", "Visio2Draw");
            res.set("FileDescription", "Visio to draw.io / SVG / PNG Stencil Converter");
            res.set("LegalCopyright", "Visio2Draw");
            if let Err(e) = res.compile() {
                eprintln!("Warning: Failed to compile windows resource: {}", e);
            }

            // For GNU ld toolchain (x86_64-pc-windows-gnu), winres compiles resource.o into libresource.a.
            // GNU ld will not pull resource.o out of a static archive without an unresolved symbol.
            // Passing resource.o directly via link-arg ensures the .rsrc section is included in the PE exe.
            if let Ok(out_dir) = std::env::var("OUT_DIR") {
                let res_o = std::path::Path::new(&out_dir).join("resource.o");
                if res_o.exists() {
                    println!("cargo:rustc-link-arg={}", res_o.display());
                }
            }
        }
    }
}
