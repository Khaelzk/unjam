//! Põe a foto e o nome do app no `unjam.exe`.
fn main() {
    println!("cargo:rerun-if-changed=ui/icone.ico");
    winresource::WindowsResource::new()
        .set_icon("ui/icone.ico")
        .set("ProductName", "Unjam")
        .set("FileDescription", "Unjam")
        .compile()
        .expect("não deu para pôr o ícone no programa");
}
