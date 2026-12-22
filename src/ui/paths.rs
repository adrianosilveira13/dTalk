//! Live route labels for this process. Do not merge Iroh relay paths with
//! volunteers who have a forwarding assignment in the video tree.
use moxim::i18n::{interpolate, tr};
use peer_rooms::{LinkInfo, PathKind, VideoEdge};

pub(super) fn ping_label(ms: Option<u32>) -> String {
    match ms {
        None => "—".to_owned(),
        Some(0) => tr("< 1 ms").to_owned(),
        Some(v) => interpolate("{v} ms", &[&v]),
    }
}

pub(super) fn call_latency(links: &[LinkInfo]) -> String {
    ping_label(
        links
            .iter()
            .filter(|l| l.in_voice)
            .filter_map(|l| l.rtt_ms)
            .max(),
    )
}

pub(super) fn upload_label(kbps: Option<u32>) -> String {
    kbps.map_or_else(
        || tr("Medindo…").to_owned(),
        |value| moxim::i18n::decimal(format!("{:.2} Mbps", f64::from(value) / 1000.)),
    )
}

pub(super) struct VideoStatus {
    pub route: String,
    pub rtt_label: &'static str,
    pub rtt: String,
    pub note: String,
}

pub(super) fn video_status(links: &[LinkInfo], mine: bool) -> VideoStatus {
    use VideoEdge::*;
    let sends = links
        .iter()
        .filter(|l| matches!(l.video, Some(ToViewer | ToHelper)));
    if mine {
        let count = sends.clone().count();
        let relay = sends.clone().filter(|l| l.path == PathKind::Relay).count();
        let direct = sends.clone().filter(|l| l.path == PathKind::Direct).count();
        let helpers = sends.clone().filter(|l| l.video == Some(ToHelper)).count();
        let route = if count == 0 {
            tr("Sem espectadores").into()
        } else if relay + direct < count {
            interpolate("{count} · verificando rotas", &[&count])
        } else {
            interpolate("Diretas {direct}  ·  Relay {relay}", &[&direct, &relay])
        };
        return VideoStatus {
            route,
            rtt_label: tr("Maior ida e volta"),
            rtt: ping_label(sends.filter_map(|l| l.rtt_ms).max()),
            note: interpolate(
                "Envios deste PC  ·  {} a espectadores  ·  {helpers} a voluntários",
                &[&(count - helpers), &helpers],
            ),
        };
    }
    let upstream = links
        .iter()
        .find(|l| matches!(l.video, Some(FromSource | FromHelper)));
    let route = match upstream {
        None => tr("Aguardando vídeo").into(),
        Some(l) => {
            let from = if l.video == Some(FromSource) {
                tr("Origem")
            } else {
                tr("Voluntário")
            };
            let path = match l.path {
                PathKind::Direct => tr("Direta"),
                PathKind::Relay => tr("Relay"),
                PathKind::Pending => tr("Verificando…"),
            };
            format!("{from}  ·  {path}")
        }
    };
    VideoStatus {
        route,
        rtt_label: tr("Ida e volta do vídeo"),
        rtt: ping_label(upstream.and_then(|l| l.rtt_ms)),
        note: match sends.count() {
            0 => tr("A latência indica o caminho até quem lhe envia o vídeo.").into(),
            1 => tr("Seu PC também repassa o vídeo a uma pessoa.").into(),
            n => interpolate("Seu PC também repassa o vídeo a {n} pessoas.", &[&n]),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VideoEdge::*;

    fn link(video: Option<VideoEdge>, path: PathKind, rtt_ms: u32) -> LinkInfo {
        LinkInfo {
            feedback: false,
            attachments: false,
            groups: false,
            group_delivery: false,
            id: 1,
            path,
            rtt_ms: Some(rtt_ms),
            video,
            in_voice: video.is_some(),
        }
    }

    #[test]
    fn voice_and_video_ignore_unrelated_links() {
        let links = [
            link(Some(FromHelper), PathKind::Direct, 22),
            link(None, PathKind::Relay, 310),
            link(Some(ToViewer), PathKind::Relay, 56),
        ];
        assert_eq!(call_latency(&links), "56 ms");
        let viewer = video_status(&links[..2], false);
        assert_eq!(viewer.route, "Voluntário  ·  Direta");
        assert_eq!(viewer.rtt, "22 ms");
        let sender = video_status(&links[1..], true);
        assert_eq!(sender.rtt, "56 ms");
        assert_eq!(sender.route, "Diretas 0  ·  Relay 1");
        assert_eq!(video_status(&[], true).rtt, "—");
        assert_eq!(video_status(&[], false).route, "Aguardando vídeo");
    }
}
