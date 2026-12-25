fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut resources = winresource::WindowsResource::new();
    // The DLL is loaded into other programs: complete publisher details, as
    // on mac-flavor-windows.exe, are what antivirus heuristics expect (issue #82), and
    // code signing checks that every signed file names the same product.
    resources.set("ProductName", "MAC-Flavor Windows");
    resources.set("FileDescription", "MAC-Flavor Windows genie minimize hook");
    resources.set("CompanyName", "MAC-Flavor Windows");
    resources.set("LegalCopyright", "Copyright (c) 2026 Muelle contributors");
    resources.set("OriginalFilename", "mac_flavor_windows_hook.dll");
    resources.set("InternalName", "mac_flavor_windows_hook");
    if let Err(error) = resources.compile() {
        println!("cargo:warning=no se pudieron incrustar los recursos: {error}");
    }
}
