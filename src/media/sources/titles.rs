//! Public window titles for the local picker, never capture handles. The
//! system picker is still authoritative and titles never enter the mesh.
use anyhow::{Context, Result};
use ashpd::zbus::{Connection, OwnedVariant, Proxy};
use std::{
    collections::{HashMap, HashSet},
    env,
    time::Duration,
};
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ConnectionExt},
};

/// Call on a worker only. A missing or restricted list is a normal condition.
pub fn window_titles() -> Vec<String> {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktops.split(':').any(|d| d.eq_ignore_ascii_case("KDE"))
        && let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        && let Ok(Ok(titles)) = runtime
            .block_on(async { tokio::time::timeout(Duration::from_millis(1200), kwin()).await })
        && !titles.is_empty()
    {
        return titles;
    }
    // An XWayland list would omit the native windows and is not an
    // alternative way of accessing a compositor's protected window list.
    if env::var_os("WAYLAND_DISPLAY").is_none()
        && env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland")
        && env::var_os("DISPLAY").is_some()
    {
        return x11().unwrap_or_default();
    }
    Vec::new()
}

fn title(raw: &str) -> Option<String> {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect();
    (!clean.is_empty()).then_some(clean)
}

// KWin returns each window once per matching desktop. Match IDs carry an
// action prefix. Keep the window results only and never call Run.
type Matches<T> = Vec<(
    String,
    String,
    String,
    T,
    f64,
    HashMap<String, OwnedVariant>,
)>;

fn normal_windows<T>(matches: Matches<T>) -> Vec<String> {
    let mut seen = HashSet::new();
    matches
        .into_iter()
        .filter_map(|(id, text, ..)| {
            if !id.starts_with("0_") || !seen.insert(id) {
                return None;
            }
            title(&text)
        })
        .collect()
}

async fn kwin() -> Result<Vec<String>> {
    let connection = Connection::session().await?;
    let proxy = Proxy::new(
        &connection,
        "org.kde.KWin",
        "/WindowsRunner",
        "org.kde.krunner1",
    )
    .await?;
    let message = proxy.call_method("Match", &("",)).await?;
    let body = message.body();
    // Some versions advertise unsigned relevance but send a signed integer.
    if let Ok(rows) = body.deserialize::<Matches<i32>>() {
        return Ok(normal_windows(rows));
    }
    Ok(normal_windows(body.deserialize::<Matches<u32>>()?))
}

fn x11() -> Result<Vec<String>> {
    let (conn, index) = x11rb::connect(None)?;
    let root = conn
        .setup()
        .roots
        .get(index)
        .context("Tela indisponível.")?
        .root;
    let atom = |key: &[u8]| -> Result<u32> { Ok(conn.intern_atom(true, key)?.reply()?.atom) };
    let list = atom(b"_NET_CLIENT_LIST_STACKING")?;
    let utf8 = atom(b"UTF8_STRING")?;
    let caption = atom(b"_NET_WM_NAME")?;
    let data = conn
        .get_property(false, root, list, AtomEnum::WINDOW, 0, 1024)?
        .reply()?;
    let mut names = Vec::new();
    let mut windows: Vec<_> = data.value32().context("Sem janelas.")?.collect();
    windows.reverse();
    for id in windows {
        // Windows can close between these requests.
        for (key, format) in [
            (caption, utf8),
            (AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()),
        ] {
            if key != 0
                && format != 0
                && let Ok(value) = conn.get_property(false, id, key, format, 0, 256)?.reply()
                && let Some(name) = title(&String::from_utf8_lossy(&value.value))
            {
                names.push(name);
                break;
            }
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_distinct_windows_with_the_same_caption_but_skip_desktops() {
        let row = |id: &str, text: &str| {
            (
                id.to_string(),
                text.to_string(),
                String::new(),
                10,
                0.,
                HashMap::new(),
            )
        };
        assert_eq!(
            normal_windows(vec![
                row("0_a", "Notas\n"),
                row("8_a", "Área de trabalho"),
                row("0_a", "Notas"),
                row("0_b", "Notas"),
                row("0_c", "  "),
                row("0_d", "Partida")
            ]),
            ["Notas", "Notas", "Partida"]
        );
    }
}
