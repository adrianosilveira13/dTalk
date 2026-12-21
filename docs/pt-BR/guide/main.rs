//! Optional local guide with embedded documents. Listen on loopback only.
//! The user can explicitly select a local package in Explorer.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "../../../src/profile_path.rs"]
mod profile_path;
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Duration,
};

const PORT: u16 = if cfg!(guia_teste) { 47684 } else { 47683 };
const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json";
const VERSION: &str = include_str!("../../../dist/guia/version.txt");
const MISSING: &[u8] = "<!doctype html><html lang='pt-BR'><meta charset='utf-8'><title>Arquivos do Manga</title><link rel='stylesheet' href='/base.css'><main class='wrap'><h1>Arquivo indisponível</h1><p>Verifique se o pacote desta versão está na pasta Pacotes do Manga. Se recebeu o aplicativo de alguém, peça o arquivo a essa pessoa ou consulte a pasta em que o salvou.</p><a href='/pacotes'>Voltar aos arquivos</a></main></html>".as_bytes();
const END: &[u8] = "<!doctype html><html lang='pt-BR'><meta charset='utf-8'><title>Guia encerrado</title><main><h1>Guia encerrado</h1><p>O Manga continua funcionando. Para rever estas instruções, abra <b>Guia do Manga</b> no menu Iniciar.</p></main></html>".as_bytes();

enum Package {
    App,
    File(String),
    Folder(String),
}

fn package(route: &str) -> Option<Package> {
    use Package::*;
    Some(match route {
        "/mostrar-executavel" => App,
        "/mostrar-instalador" => File(format!("Manga-Setup-{VERSION}-x64.exe")),
        "/mostrar-portatil" => File(format!("Manga-Windows-{VERSION}-x64.zip")),
        "/mostrar-fonte" => File(format!("Manga-fonte-{VERSION}.zip")),
        "/mostrar-protocolo" => File(format!("dTalk-Draft-2-v{VERSION}.zip")),
        "/mostrar-relay" => File(format!("dTalk-Relay-Draft-2-v{VERSION}-x64.zip")),
        "/mostrar-somas" => File(format!("SHA256SUMS-{VERSION}.txt")),
        "/mostrar-bundle" => File(format!("Manga-{VERSION}.bundle")),
        "/mostrar-repositorio" => Folder(format!("Manga-{VERSION}-repositorio")),
        _ => return None,
    })
}

fn explorer() -> Option<Command> {
    let windows = PathBuf::from(std::env::var_os("WINDIR")?);
    if !windows.is_absolute() {
        return None;
    }
    Some(Command::new(windows.join("explorer.exe")))
}

// Never serve files from disk over HTTP or execute a package.
fn show(package: Package) -> Option<()> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let base = profile_path::location(&local).join("Pacotes");
    let (path, folder) = match package {
        Package::App => (
            std::env::current_exe().ok()?.with_file_name("Manga.exe"),
            false,
        ),
        Package::Folder(name) => (base.join(name), true),
        Package::File(name) => (base.join(name), false),
    };
    if !path.is_absolute() || (folder && !path.is_dir()) || (!folder && !path.is_file()) {
        return None;
    }
    let mut command = explorer()?;
    if !folder {
        command.arg("/select,");
    }
    command.arg(path).spawn().ok()?;
    Some(())
}

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/" => (HTML, include_bytes!("../../../dist/guia/inicio.html")),
        "/p2p" => (HTML, include_bytes!("../../../dist/guia/p2p.html")),
        "/protocol" => (HTML, include_bytes!("../../../dist/guia/protocol.html")),
        "/metricas" => (HTML, include_bytes!("../../../dist/guia/metricas.html")),
        "/medicoes" => (HTML, include_bytes!("../../../dist/guia/medicoes.html")),
        "/testes" => (HTML, include_bytes!("../../../dist/guia/testes.html")),
        "/pacotes" => (HTML, include_bytes!("../../../dist/guia/pacotes.html")),
        "/schema.json" => (JSON, include_bytes!("../../protocol/schema.json")),
        "/vectors.json" => (JSON, include_bytes!("../../../mesh/tests/vectors.json")),
        "/emoji.rs" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../protocol/src/emoji.rs"),
        ),
        "/attachment.rs" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../mesh/src/attachment.rs"),
        ),
        "/license.txt" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../licenses/Protocolo.txt"),
        ),
        "/base.css" => (CSS, include_bytes!("base.css")),
        "/inicio.css" => (CSS, include_bytes!("inicio.css")),
        "/documento.css" => (CSS, include_bytes!("documento.css")),
        "/metricas.css" => (CSS, include_bytes!("metricas.css")),
        "/metricas.mjs" => (JS, include_bytes!("metricas.mjs")),
        "/grafico.mjs" => (JS, include_bytes!("grafico.mjs")),
        "/analise.mjs" => (JS, include_bytes!("analise.mjs")),
        "/exemplo.mjs" => (JS, include_bytes!("exemplo.mjs")),
        "/participantes.png" => ("image/png", include_bytes!("participantes.png")),
        "/vento.png" => ("image/png", include_bytes!("vento.png")),
        "/cache.png" => ("image/png", include_bytes!("cache.png")),
        "/conversa.png" => ("image/png", include_bytes!("conversa.png")),
        "/contribuicao.png" => ("image/png", include_bytes!("contribuicao.png")),
        "/telas.png" => ("image/png", include_bytes!("telas.png")),
        "/janela.png" => ("image/png", include_bytes!("janela.png")),
        "/chamada.png" => ("image/png", include_bytes!("chamada.png")),
        "/criar.png" => ("image/png", include_bytes!("criar.png")),
        "/configuracoes.png" => ("image/png", include_bytes!("configuracoes.png")),
        "/fundo-canal.png" => ("image/png", include_bytes!("fundo-canal.png")),
        "/soundboard.png" => ("image/png", include_bytes!("soundboard.png")),
        "/adicionar-som.png" => ("image/png", include_bytes!("adicionar-som.png")),
        "/recorte-perfil.png" => ("image/png", include_bytes!("recorte-perfil.png")),
        "/sons.png" => ("image/png", include_bytes!("sons.png")),
        "/microfone-ligado.png" => ("image/png", include_bytes!("microfone-ligado.png")),
        "/microfone.png" => ("image/png", include_bytes!("microfone.png")),
        "/fone.png" => ("image/png", include_bytes!("fone.png")),
        "/voz.png" => ("image/png", include_bytes!("voz.png")),
        "/atalhos.png" => ("image/png", include_bytes!("atalhos.png")),
        "/rotas.png" => ("image/png", include_bytes!("rotas.png")),
        "/rede.png" => ("image/png", include_bytes!("rede.png")),
        "/qualidade.png" => ("image/png", include_bytes!("qualidade.png")),
        "/coleta.png" => ("image/png", include_bytes!("coleta.png")),
        "/icone.png" | "/favicon.ico" => ("image/png", include_bytes!("../../../assets/manga.png")),
        "/regular.ttf" => (
            "font/ttf",
            include_bytes!("../../../assets/manrope-500.ttf"),
        ),
        "/forte.ttf" => (
            "font/ttf",
            include_bytes!("../../../assets/manrope-800.ttf"),
        ),
        "/titulo.ttf" => ("font/ttf", include_bytes!("../../../assets/space-700.ttf")),
        _ => return None,
    })
}

fn serve(mut stream: TcpStream) -> io::Result<bool> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut bytes = [0u8; 8192];
    let mut size = 0;
    let header_end = loop {
        if let Some(end) = bytes[..size].windows(4).position(|s| s == b"\r\n\r\n") {
            break end;
        }
        let n = stream.read(&mut bytes[size..])?;
        if n == 0 {
            return Ok(false);
        }
        size += n;
    };
    let Ok(headers) = std::str::from_utf8(&bytes[..header_end]) else {
        return Ok(false);
    };
    let mut lines = headers.lines();
    let mut request = lines.next().unwrap_or_default().split_whitespace();
    let method = request.next().unwrap_or_default();
    let path = request.next().unwrap_or_default();
    let same = |name: &str, expected: &str| {
        let mut headers = lines
            .clone()
            .filter_map(|s| s.split_once(':'))
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim());
        headers.next() == Some(expected) && headers.next().is_none()
    };
    let host = format!("127.0.0.1:{PORT}");
    let host_ok = same("host", &host);
    let local_form = host_ok && method == "POST" && same("origin", &format!("http://{host}"));
    let quit = local_form && path == "/encerrar";
    let response: Option<(&str, &[u8])> = if quit {
        Some((HTML, END))
    } else if local_form && let Some(package) = package(path) {
        if show(package).is_some() {
            stream.write_all(b"HTTP/1.1 204 No Content\r\nX-Manga-Guide: 1\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            return Ok(false);
        }
        Some((HTML, MISSING))
    } else if host_ok && matches!(method, "GET" | "HEAD") {
        asset(path)
    } else {
        None
    };
    let status = if response.is_some() {
        "200 OK"
    } else {
        "404 Not Found"
    };
    let (kind, body) = response.unwrap_or(("text/plain", b"404"));
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nX-Manga-Guide: 1\r\nX-Manga-Version: {VERSION}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nCross-Origin-Opener-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; img-src 'self'; font-src 'self'; style-src 'self'; script-src 'self'; connect-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if method != "HEAD" {
        stream.write_all(body)?;
    }
    Ok(quit)
}

fn open() {
    let mut path = "";
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--somente-guia" => return,
            "--p2p" => path = "p2p",
            "--metricas" => path = "metricas",
            "--pacotes" => path = "pacotes",
            _ => {}
        }
    }
    if let Some(mut command) = explorer() {
        let _ = command
            .arg(format!("http://127.0.0.1:{PORT}/{path}"))
            .spawn();
    }
}

fn main() -> io::Result<()> {
    let addr = (Ipv4Addr::LOCALHOST, PORT);
    let listener = match TcpListener::bind(addr) {
        Ok(listener) => listener,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            let mut check = TcpStream::connect(addr)?;
            check.set_read_timeout(Some(Duration::from_secs(2)))?;
            write!(
                check,
                "HEAD / HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n"
            )?;
            let mut data = String::new();
            check.take(4096).read_to_string(&mut data)?;
            if data
                .lines()
                .any(|s| s == format!("X-Manga-Version: {VERSION}"))
            {
                open();
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    open();
    // Speculative browser connections must not delay module requests.
    static STOP: AtomicBool = AtomicBool::new(false);
    static CLIENTS: AtomicUsize = AtomicUsize::new(0);
    for client in listener.incoming().flatten() {
        if STOP.load(Ordering::Acquire) {
            break;
        }
        if CLIENTS.load(Ordering::Relaxed) >= 16 {
            continue;
        }
        CLIENTS.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            if serve(client).unwrap_or(false) {
                STOP.store(true, Ordering::Release);
                let _ = TcpStream::connect(addr);
            }
            CLIENTS.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(())
}
