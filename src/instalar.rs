//! Baixa o Soloist do site do Spotify, confere quem assinou e o amarra ao app.
//! O Spotify não deixa distribuir o player junto: cada pessoa baixa o dela.
use crate::erro::Erro;
use reqwest::StatusCode;
use reqwest::header::{IF_MODIFIED_SINCE, LAST_MODIFIED};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};
use tokio::process::{Child, Command};
use tokio::time::timeout;

const ENDERECO: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
/// Cada versão vale 90 dias. Procurar toda semana deixa folga de sobra.
const PROCURAR_CADA: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MAX_BAIXADO: usize = 100 << 20;
const MAX_PROGRAMA: u64 = 300 << 20;
const LIMITE_SEM_DADOS: Duration = Duration::from_secs(20);
const SEM_JANELA: u32 = 0x0800_0000;

/// O caminho do programa, baixando se ele falta, venceu ou pode ter versão nova.
pub async fn programa(pasta: &Path, vencido: bool, andou: impl Fn(u8)) -> Result<PathBuf, Erro> {
    let programa = pasta.join("programa").join("soloist.exe");
    let etiqueta = pasta.join("programa").join("versao");
    let ja_tem = programa.exists();
    // Dentro dela vai a data da versão; ela mesma é regravada a cada procura.
    let procurada = std::fs::metadata(&etiqueta).and_then(|m| m.modified());
    let ha_pouco = procurada.is_ok_and(|quando| {
        let idade = SystemTime::now().duration_since(quando);
        idade.is_ok_and(|i| i < PROCURAR_CADA)
    });
    if ja_tem && ha_pouco && !vencido {
        return Ok(programa);
    }
    match baixar(&programa, &etiqueta, ja_tem, &andou).await {
        // Sem internet, a versão que já está aqui ainda serve.
        Err(_) if ja_tem && !vencido => Ok(programa),
        outra => outra.map(|()| programa),
    }
}

async fn baixar(
    programa: &Path,
    etiqueta: &Path,
    ja_tem: bool,
    andou: &impl Fn(u8),
) -> Result<(), Erro> {
    let http = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(LIMITE_SEM_DADOS)
        .read_timeout(LIMITE_SEM_DADOS)
        .build()?;
    let mut pedido = http.get(ENDERECO);
    let antiga = std::fs::read_to_string(etiqueta).ok().filter(|_| ja_tem);
    if let Some(antiga) = &antiga {
        pedido = pedido.header(IF_MODIFIED_SINCE, antiga);
    }
    let mut resposta = pedido.send().await?;
    let nova = resposta.headers().get(LAST_MODIFIED);
    let nova = nova
        .and_then(|d| d.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let mesma = !nova.is_empty() && antiga.as_ref() == Some(&nova);
    if mesma || resposta.status() == StatusCode::NOT_MODIFIED {
        std::fs::write(etiqueta, antiga.unwrap_or_default())?;
        return Ok(());
    }
    if !resposta.status().is_success() {
        let status = resposta.status().as_u16();
        let texto = format!("o site do Spotify não entregou o player ({status})");
        return Err(Erro::Programa(texto));
    }
    andou(0);
    let total = resposta.content_length().unwrap_or(0).max(1);
    let mut pacote = Vec::new();
    let mut contada = 0;
    while let Some(pedaco) = resposta.chunk().await? {
        pacote.extend_from_slice(&pedaco);
        if pacote.len() > MAX_BAIXADO {
            return Err(Erro::Programa("o player veio grande demais".into()));
        }
        let parte = (pacote.len() as u64 * 100 / total).min(100) as u8;
        if parte > contada {
            contada = parte;
            andou(parte);
        }
    }
    if contada < 100 {
        andou(100);
    }
    let ao_lado = programa.with_extension("novo.exe");
    let destino = ao_lado.clone();
    tokio::task::spawn_blocking(move || abrir_pacote(pacote, &destino))
        .await
        .map_err(|e| Erro::Programa(format!("não deu para abrir o player baixado: {e}")))??;
    if let Err(e) = conferir_assinatura(&ao_lado).await {
        let _ = std::fs::remove_file(&ao_lado);
        return Err(e);
    }
    std::fs::rename(&ao_lado, programa)?;
    std::fs::write(etiqueta, nova)?;
    Ok(())
}

/// Tira só o `soloist.exe` do pacote; o nome dentro dele nunca vira caminho no disco.
fn abrir_pacote(pacote: Vec<u8>, destino: &Path) -> Result<(), Erro> {
    let estragado = |e: String| Erro::Programa(format!("o player baixado veio estragado: {e}"));
    let mut pacote =
        zip::ZipArchive::new(std::io::Cursor::new(pacote)).map_err(|e| estragado(e.to_string()))?;
    let nome = pacote
        .file_names()
        .filter_map(|n| Some(n.ok()?.into_owned()))
        .find(|n| n.rsplit(['/', '\\']).next() == Some("soloist.exe"))
        .ok_or_else(|| estragado("falta o programa".into()))?;
    let arquivo = pacote
        .by_name(&nome)
        .map_err(|e| estragado(e.to_string()))?;
    if let Some(pasta) = destino.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let mut saida = std::fs::File::create(destino)?;
    let copiado = std::io::copy(&mut arquivo.take(MAX_PROGRAMA), &mut saida)?;
    if copiado == MAX_PROGRAMA {
        return Err(estragado("é grande demais".into()));
    }
    Ok(())
}

/// Só roda o que o próprio Spotify assinou.
async fn conferir_assinatura(programa: &Path) -> Result<(), Erro> {
    const PERGUNTA: &str = "$a = Get-AuthenticodeSignature -LiteralPath $env:UNJAM_CONFERIR; \
        Write-Output \"$($a.Status)|$($a.SignerCertificate.Subject)\"";
    let mut comando = Command::new("powershell.exe");
    comando
        .args(["-NoProfile", "-NonInteractive", "-Command", PERGUNTA])
        .env("UNJAM_CONFERIR", programa)
        // Aberto a partir do PowerShell 7, o antigo herdaria os módulos dele e não acharia os seus.
        .env_remove("PSModulePath")
        .stdin(Stdio::null())
        .creation_flags(SEM_JANELA)
        .kill_on_drop(true);
    let saida = timeout(Duration::from_secs(30), comando.output()).await;
    let resposta = match saida {
        Ok(saida) => String::from_utf8_lossy(&saida?.stdout).trim().to_string(),
        Err(_) => String::new(),
    };
    match assinado_pelo_spotify(&resposta) {
        true => Ok(()),
        false => Err(Erro::Programa(
            "não deu para confirmar que o player baixado é mesmo do Spotify".into(),
        )),
    }
}

fn assinado_pelo_spotify(resposta: &str) -> bool {
    resposta.split_once('|').is_some_and(|(estado, quem)| {
        estado == "Valid"
            // Entre aspas, uma vírgula faria parte do nome.
            && !quem.contains('"')
            && quem.split(',').any(|parte| parte.trim() == "O=Spotify AB")
    })
}

/// Enquanto existir, segura o player; quando o app acaba, até por queda, o Windows o fecha junto.
#[cfg(windows)]
pub struct Amarra(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
// SAFETY: é só um número que identifica o grupo; o Windows aceita de qualquer linha de execução.
unsafe impl Send for Amarra {}
#[cfg(windows)]
// SAFETY: idem, e nada aqui muda o valor depois de criado.
unsafe impl Sync for Amarra {}

#[cfg(windows)]
pub fn amarrar(filho: &Child) -> Option<Amarra> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    let processo = filho.raw_handle()?;
    // SAFETY: a estrutura é só números, para os quais zero vale, e vive durante a chamada; os
    // identificadores foram criados aqui ou pertencem ao filho, que ainda existe.
    unsafe {
        let grupo = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if grupo.is_null() {
            return None;
        }
        let amarra = Amarra(grupo);
        let mut limites: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let tamanho = size_of_val(&limites) as u32;
        let deu = SetInformationJobObject(
            grupo,
            JobObjectExtendedLimitInformation,
            (&raw const limites).cast(),
            tamanho,
        ) != 0
            && AssignProcessToJobObject(grupo, processo) != 0;
        deu.then_some(amarra)
    }
}

#[cfg(windows)]
impl Drop for Amarra {
    fn drop(&mut self) {
        // SAFETY: o grupo foi criado em `amarrar` e só é fechado aqui.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}
