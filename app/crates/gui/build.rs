//! On Windows, put pcbferry's icon into pcbferry-app.exe (Explorer, the taskbar, shortcuts).

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/pcbferry.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/icons/pcbferry.ico");
        res.compile().expect("couldn't embed the icon");
    }
}
