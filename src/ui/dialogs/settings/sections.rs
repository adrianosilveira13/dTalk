//! A single ordered index drives both navigation and search. Queries never
//! include other users' names, server data or the Windows device list.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Profile,
    Mic,
    Voice,
    Output,
    Video,
    Sounds,
    Keys,
    Updates,
    Storage,
    Network,
}

impl Page {
    pub const ALL: [Self; 10] = [
        Self::Profile,
        Self::Mic,
        Self::Voice,
        Self::Output,
        Self::Video,
        Self::Sounds,
        Self::Keys,
        Self::Updates,
        Self::Storage,
        Self::Network,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Profile => "Meu perfil",
            Self::Mic => "Microfone",
            Self::Voice => "Perfil de voz",
            Self::Output => "Saída de áudio",
            Self::Video => "Transmissão",
            Self::Sounds => "Sons e avisos",
            Self::Keys => "Atalhos",
            Self::Updates => "Atualizações",
            Self::Storage => "Armazenamento e dados",
            Self::Network => "Rede e contribuição",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Profile => ic::USER_CIRCLE,
            Self::Mic => ic::MICROPHONE,
            Self::Voice => ic::WAVEFORM,
            Self::Output => ic::HEADPHONES,
            Self::Video => ic::MONITOR_PLAY,
            Self::Sounds => ic::BELL,
            Self::Keys => ic::KEYBOARD,
            Self::Updates => ic::ARROWS_CLOCKWISE,
            Self::Storage => ic::FOLDER_OPEN,
            Self::Network => ic::WIFI_HIGH,
        }
    }

    pub fn group(self) -> Option<&'static str> {
        match self {
            Self::Profile => Some("CONTA"),
            Self::Mic => Some("VOZ E VÍDEO"),
            Self::Keys => Some("APLICATIVO"),
            _ => None,
        }
    }

    pub fn global(self) -> bool {
        matches!(self, Self::Keys | Self::Updates | Self::Storage)
    }

    pub fn hint(self, room: bool, live: bool) -> &'static str {
        match self {
            Self::Profile if room => {
                "Escolha se quer mostrar a foto neste servidor. Use PNG ou JPEG de até 16 MiB."
            }
            Self::Profile => {
                "Escolha se quer mostrar a foto onde usa este perfil. Use PNG ou JPEG de até 16 MiB."
            }
            Self::Mic => "Escolha a entrada e ouça como sua voz vai soar.",
            Self::Voice => {
                "Os filtros atuam só no seu microfone. O som compartilhado do jogo não muda."
            }
            Self::Output => "Escolha onde ouvir a chamada e ajuste os volumes.",
            Self::Video if live => {
                "O vídeo pode pausar por um instante ao aplicar as mudanças. A voz continua."
            }
            Self::Video => "Defina como compartilhar a tela e acompanhar o chat.",
            Self::Sounds => {
                "Escolha o que ouvir neste PC. O volume da voz e do jogo permanece igual."
            }
            Self::Keys => "Controle a chamada sem sair do jogo.",
            Self::Storage => "Gerencie a pasta dos servidores, o cache e o espaço usado neste PC.",
            Self::Network => "O upload do PC é dividido entre os servidores. A voz tem prioridade.",
            Self::Updates => "Escolha quando baixar e instalar novas versões neste PC.",
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            Self::Profile => {
                "meu conta nome exibicao apelido avatar jogador usuario identidade perfil foto compartilhar compartilhamento icone imagem nickname"
            }
            Self::Mic => {
                "audio entrada volume voz falar microfone testar gravar ouvir escutar amostra nivel filtro isolamento isolar ruidos reducao reduzir cancelar cancelamento ruido supressao barulho som ambiente mouse ventilador dispositivo headset padrao windows"
            }
            Self::Voice => {
                "voz perfil focada entrada direta personalizado filtros cancelamento cancelar eco retorno alto falantes ganho automatico agc aec isolamento ruido ruidos microfone processamento adaptar reduzir reducao vento rajada rajadas"
            }
            Self::Output => {
                "audio saida som voz participantes conversa ouvir controle volume jogo jogos game gameplay fones ouvido alto falantes caixa headset dispositivo windows padrao mixer"
            }
            Self::Sounds => {
                "som sons volume avisos alertas notificacoes efeitos eventos chamada entrar entrada sair saida canal conectou desconectou participante microfone ativar silenciar transmissao compartilhar tela mensagem mensagens privadas diretas dm ouvir"
            }
            Self::Video => {
                "video tela compartilhar compartilhamento transmitir transmissao resolucao qualidade 720p 1080p 1440p 30 60 fps taxa quadros codificador codec h264 h 264 amd amf nvidia nvenc intel qsv cpu x264 cursor mouse ponteiro chat conversa mensagens"
            }
            Self::Keys => {
                "atalhos teclado teclas jogo foco apertar segurar pressionar falar voz ptt push to talk f2 f3 f5 f6 f7 f12 mouse 4 5 microfone silenciar som f8 f9 f10 ctrl shift comandos encerrar chamada transmitir ajuda"
            }
            Self::Network => {
                "rede contribuicao contribuir minha internet p2p banda upload velocidade limite limites sem limite ilimitado percentual porcentagem adaptativo reduzir velocidade repasse mbps cota por sessao sem cota dados ilimitada franquia mib gib video repassar assistir nunca ajuda trafego coleta metricas locais historico relatorios privacidade reconectar reconexao testar teste conexao diagnostico latencia ping jitter variacao perda congestionamento"
            }
            Self::Storage => {
                "armazenamento e dados pasta dos servidores local mudar mover diretorio disco unidade servidores historico arquivos localizacao limpar cache espaco tamanho imagens sons limite retencao dias copias fotos foto de perfil baixar download automatico automaticamente compartilhar compartilhamento redistribuir membros autorizados miniaturas ao conectar soundboard efeitos sonoros"
            }
            Self::Updates => {
                "atualizacoes atualizacao atualizar automatica automaticas instalar instalacao baixar download versao reiniciar adiar sair verificar github"
            }
        }
    }

    pub fn matches(self, query: &str) -> bool {
        query
            .split_whitespace()
            .filter(|word| {
                !matches!(
                    *word,
                    "de" | "da"
                        | "do"
                        | "dos"
                        | "das"
                        | "e"
                        | "a"
                        | "o"
                        | "com"
                        | "ao"
                        | "para"
                        | "em"
                )
            })
            .all(|word| {
                self.keywords()
                    .split_whitespace()
                    .any(|term| term.starts_with(word))
            })
    }

    // Prefer the intended page over incidental words such as 'microfone' in Shortcuts.
    pub fn first(query: &str) -> Option<Self> {
        // "Volume da voz" has always selected the participant playback mix.
        if query.split_whitespace().any(|word| word == "volume") && Self::Output.matches(query) {
            return Some(Self::Output);
        }
        Self::ALL
            .into_iter()
            .filter(|page| page.matches(query))
            .min_by_key(|page| !search_key(page.title()).contains(query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_common_terms_find_their_settings() {
        for page in Page::ALL {
            assert_eq!(Page::first(&search_key(page.title())), Some(page));
        }
        for (query, page) in [
            ("  FONE  de ouvido", Page::Output),
            ("saída", Page::Output),
            ("SAI\u{301}DA", Page::Output),
            ("isolamento de Ruídos", Page::Mic),
            ("cancelamento de ruído", Page::Mic),
            ("fones de ouvido", Page::Output),
            ("cancelamento de eco", Page::Voice),
            ("ganho automático", Page::Voice),
            ("voz focada", Page::Voice),
            ("reduzir vento", Page::Voice),
            ("compartilhar foto", Page::Profile),
            ("baixar fotos de perfil automaticamente", Page::Storage),
            ("compartilhar fotos em cache", Page::Storage),
            ("entrada direta", Page::Voice),
            ("compartilhamento de tela", Page::Video),
            ("som do jogo", Page::Output),
            ("microfone", Page::Mic),
            ("testar áudio", Page::Mic),
            ("voz volume", Page::Output),
            ("volume de entrada", Page::Mic),
            ("volume de saída", Page::Output),
            ("sons e avisos", Page::Sounds),
            ("notificações", Page::Sounds),
            ("volume dos avisos", Page::Sounds),
            ("mensagem privada", Page::Sounds),
            ("exibição", Page::Profile),
            ("H.264", Page::Video),
            ("60 FPS", Page::Video),
            ("atalhos", Page::Keys),
            ("Apertar para falar", Page::Keys),
            ("Push to talk", Page::Keys),
            ("teclado", Page::Keys),
            ("Ctrl + Shift + F9", Page::Keys),
            ("ATUALIZAÇÕES", Page::Updates),
            ("reiniciar", Page::Updates),
            ("pasta dos servidores", Page::Storage),
            ("Minha rede", Page::Network),
            ("limite de upload", Page::Network),
            ("métricas locais", Page::Network),
            ("P2P", Page::Network),
            ("reconexão", Page::Network),
        ] {
            assert_eq!(Page::first(&search_key(query)), Some(page), "{query}");
        }
        assert_eq!(Page::first("laranja"), None);
    }
}
