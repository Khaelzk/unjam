//! Põe a foto e o nome do app no `unjam.exe`.
const MANIFESTO: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=ui/icone.ico");
    winresource::WindowsResource::new()
        .set_icon("ui/icone.ico")
        .set("ProductName", "Unjam")
        .set("FileDescription", "Unjam, um player de Spotify")
        .set("CompanyName", "Khaelzk")
        .set("LegalCopyright", "GPL-3.0-or-later")
        .set("OriginalFilename", "Unjam.exe")
        .set("Comments", "https://github.com/Khaelzk/unjam")
        // Sem dizer que conhece o Windows 10, o programa não consegue pôr nada na barra de tarefas.
        .set_manifest(MANIFESTO)
        .compile()
        .expect("não deu para pôr o ícone no programa");
}
