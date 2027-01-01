//! Writes the scripts that install wall-songs on Windows into the folder of the bundle; what there
//! is to install says `installer/app.ps1`.

fn main() -> std::io::Result<()> {
    let bundle = std::env::args_os()
        .nth(1)
        .expect("the folder of the bundle");
    wstack_install::write(bundle.as_ref(), env!("CARGO_PKG_VERSION"))
}
