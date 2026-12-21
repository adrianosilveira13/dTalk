//! A single ordered index drives both navigation and search. Queries never
//! include other users' names, server data or the Windows device list.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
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
    Privacy,
    Appearance,
    Language,
    Chat,
}

impl Page {
    pub const ALL: [Self; 14] = [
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
        Self::Privacy,
        Self::Appearance,
        Self::Language,
        Self::Chat,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Privacy => tr("Privacidade"),
            Self::Appearance => tr("Aparência"),
            Self::Language => tr("Idioma"),
            Self::Chat => tr("Chat"),
            Self::Profile => tr("Meu perfil"),
            Self::Mic => tr("Microfone"),
            Self::Voice => tr("Perfil de voz"),
            Self::Output => tr("Saída de áudio"),
            Self::Video => tr("Transmissão"),
            Self::Sounds => tr("Sons e avisos"),
            Self::Keys => tr("Atalhos"),
            Self::Updates => tr("Atualizações"),
            Self::Storage => tr("Armazenamento e dados"),
            Self::Network => tr("Rede e contribuição"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Privacy => ic::SHIELD_CHECK,
            Self::Appearance => ic::PALETTE,
            Self::Language => ic::TRANSLATE,
            Self::Chat => ic::CHAT_TEXT,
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
            Self::Profile => Some(tr("CONTA")),
            Self::Mic => Some(tr("VOZ E VÍDEO")),
            Self::Keys => Some(tr("APLICATIVO")),
            _ => None,
        }
    }

    pub fn global(self) -> bool {
        matches!(
            self,
            Self::Keys
                | Self::Updates
                | Self::Storage
                | Self::Language
                | Self::Appearance
                | Self::Chat
        )
    }

    pub fn hint(self, room: bool, live: bool) -> &'static str {
        match self {
            Self::Privacy => tr("Verifique dispositivos, rotas e dados deste computador."),
            Self::Appearance => tr("Personalize as cores e o movimento neste computador."),
            Self::Language => tr("Use o idioma do sistema ou escolha um para este dispositivo."),
            Self::Chat => tr("Ajuste a leitura e a escrita em todos os chats deste dispositivo."),
            Self::Profile if room => {
                tr("Escolha se quer mostrar a foto neste servidor. Use PNG ou JPEG de até 16 MiB.")
            }
            Self::Profile => tr(
                "Escolha se quer mostrar a foto onde usa este perfil. Use PNG ou JPEG de até 16 MiB.",
            ),
            Self::Mic => tr("Escolha a entrada e ouça como sua voz vai soar."),
            Self::Voice => {
                tr("Os filtros atuam só no seu microfone. O som compartilhado do jogo não muda.")
            }
            Self::Output => tr("Escolha onde ouvir a chamada e ajuste os volumes."),
            Self::Video if live => {
                tr("O vídeo pode pausar por um instante ao aplicar as mudanças. A voz continua.")
            }
            Self::Video => tr("Defina como compartilhar a tela e acompanhar o chat."),
            Self::Sounds => {
                tr("Escolha o que ouvir neste PC. O volume da voz e do jogo permanece igual.")
            }
            Self::Keys => tr("Controle a chamada sem sair do jogo."),
            Self::Storage => {
                tr("Gerencie a pasta dos servidores, o cache e o espaço usado neste PC.")
            }
            Self::Network => {
                tr("O upload do PC é dividido entre os servidores. A voz tem prioridade.")
            }
            Self::Updates => tr("Escolha quando baixar e instalar novas versões neste PC."),
        }
    }

    // Keep every locale searchable after a language switch, including
    // common English terms printed on headsets and in game menus. Each row
    // is in pt-BR, en, es, fr, zh-Hans, ja order. CJK phrases do not rely
    // on spaces between words.
    fn keywords(self) -> [&'static str; 6] {
        match self {
            Self::Profile => [
                "meu conta nome exibicao apelido avatar jogador usuario identidade perfil foto compartilhar compartilhamento icone imagem nickname",
                "my account display name username change nickname avatar player user profile picture photo share icon image",
                "mi cuenta nombre visible mostrar cambiar apodo alias avatar jugador usuario perfil foto compartir icono imagen",
                "mon compte nom affichage affiche pseudo surnom joueur utilisateur profil photo partager icone image",
                "我的资料 个人资料 我的账号 账户 用户名 显示名称 名字 昵称 更改昵称 修改昵称 头像 更换头像 玩家 个人照片 共享头像 照片 图标 图片",
                "自分のプロフィール プロフィール写真 アカウント 表示名 名前 ユーザー名 ニックネーム アバター プレイヤー 写真を共有 画像 アイコン 名前を変更",
            ],
            Self::Mic => [
                "audio entrada volume voz falar microfone testar gravar ouvir escutar amostra nivel filtro isolamento isolar ruidos reducao reduzir cancelar cancelamento ruido supressao barulho som ambiente mouse ventilador dispositivo headset padrao windows",
                "mic microphone audio input volume voice talk record recording playback hear listen sample test level device default sensitivity sound noise isolation suppression cancellation reduction background fan mouse",
                "microfono entrada audio volumen voz grabar escuchar muestra probar prueba nivel dispositivo predeterminado sonido aislamiento supresion cancelacion reduccion ruido ambiente ventilador raton",
                "micro microphone entree audio volume voix enregistrer ecouter echantillon tester test niveau peripherique appareil defaut son isolation suppression annulation reduction bruit ambiant ventilateur souris",
                "麦克风 麦克风音量 话筒 输入设备 音频输入 输入音量 输入电平 录音 试听 测试麦克风 麦克风测试 降噪 麦克风降噪 噪声隔离 噪音消除 消除噪音 背景噪音 音频测试 默认设备",
                "マイク マイク入力 マイクの音量 マイク音量 マイクテスト マイクをテスト 入力音量 入力デバイス 入力レベル 音声入力 録音 テスト ノイズ分離 ノイズ抑制 ノイズキャンセル 雑音 背景ノイズ",
            ],
            Self::Voice => [
                "voz perfil focada entrada direta personalizado filtros cancelamento cancelar eco retorno alto falantes ganho automatico agc aec isolamento ruido ruidos microfone processamento adaptar reduzir reducao vento rajada rajadas",
                "voice profile focus focused direct input custom filters echo cancellation cancel feedback speakers automatic gain control isolation noise microphone processing reduce wind gusts",
                "perfil voz enfoque enfocada entrada directa personalizado filtros cancelacion eco retorno altavoces ganancia automatica aislamiento ruido microfono procesamiento viento",
                "profil vocal voix ciblee entree directe personnalise filtres annulation echo retour haut parleurs gain automatique bruit micro traitement vent",
                "语音配置 语音处理 人声聚焦 直接输入 自定义 音频滤波器 滤镜 回声消除 消除回声 自动增益 麦克风增益 扬声器 回音 降低风噪",
                "音声プロファイル 音声フォーカス 直接入力 カスタム フィルター エコーキャンセル エコー除去 反響 自動ゲイン ゲイン調整 音声処理 風切り音",
            ],
            Self::Output => [
                "audio saida som voz participantes conversa ouvir controle volume jogo jogos game gameplay fones ouvido alto falantes caixa headset dispositivo windows padrao mixer",
                "audio output volume voice participants chat listen sound game headphones headset earbuds speakers playback device default mixer",
                "salida audio sonido volumen voz participantes juego auriculares altavoces dispositivo escuchar predeterminado mezclador",
                "sortie audio son volume voix participants jeu casque ecouteurs haut parleurs peripherique appareil ecouter defaut mixeur",
                "音频输出 输出设备 输出音量 游戏音量 语音音量 音量调节 参与者语音 游戏声音 扬声器 耳机 声音输出 混音器 音箱 耳麦 播放设备",
                "音声出力 出力デバイス 出力音量 ゲーム音量 ゲームの音量 通話音量 音量調整 ヘッドホン ヘッドフォン イヤホン ヘッドセット スピーカー 音量ミキサー 参加者の声",
            ],
            Self::Sounds => [
                "som sons volume avisos alertas notificacoes efeitos eventos chamada entrar entrada sair saida canal conectou desconectou participante microfone ativar silenciar transmissao compartilhar tela mensagem mensagens privadas diretas dm ouvir",
                "sounds alerts volume notification notifications effects join leave channel call connect disconnect microphone mute incoming private direct message messages screen sharing",
                "sonidos avisos volumen alertas notificaciones efectos entrar salir canal llamada conectar desconectar microfono silenciar mensaje privado directo recibir",
                "sons alertes volume notifications effets rejoindre quitter salon appel connexion deconnexion micro couper message prive direct recevoir",
                "声音与提醒 通知音 提示音量 音效提醒 提醒音 通知声音 消息提醒 私信通知 进出频道 加入频道 离开频道 麦克风静音 来电",
                "サウンドと通知 通知音量 通知の音量 アラート 効果音 入退室音 チャンネル参加 チャンネル退出 個別メッセージ メッセージ通知 着信音",
            ],
            Self::Video => [
                "video tela compartilhar compartilhamento transmitir transmissao resolucao qualidade 720p 1080p 1440p 30 60 fps 30fps 60fps taxa quadros codificador codec h264 h 264 amd amf nvidia nvenc intel qsv cpu x264 cursor mouse ponteiro chat conversa mensagens",
                "screen sharing share streaming stream video resolution quality frame rate frames encoding encoder cursor pointer chat messages",
                "pantalla compartir compartida transmitir transmision video resolucion calidad tasa fotogramas codificador cursor puntero mensajes",
                "ecran partage partager diffusion diffuser video resolution qualite frequence images seconde encodeur curseur pointeur discussion messages",
                "屏幕共享 共享屏幕 分享屏幕 直播 画面 视频设置 视频质量 分辨率 清晰度 帧率 编码器 编解码器 显示光标 鼠标指针 显示聊天",
                "画面共有 画面を共有 配信 映像 ビデオ 解像度 画質 フレームレート エンコーダー コーデック カーソル ポインター チャット表示",
            ],
            Self::Keys => [
                "atalhos teclado teclas jogo foco apertar segurar pressionar falar voz ptt push to talk f2 f3 f5 f6 f7 f12 mouse 4 5 microfone silenciar som f8 f9 f10 ctrl shift comandos encerrar chamada transmitir ajuda",
                "shortcuts keyboard keys hotkeys bindings game focus hold press voice microphone mute deafen stop sharing leave call",
                "atajos teclado teclas juego foco pulsar mantener hablar voz microfono silenciar colgar llamada",
                "raccourcis clavier touches jeu focus appuyer maintenir parler voix micro couper appel maj",
                "快捷键 键盘快捷键 游戏快捷键 按键说话 按住说话 发言键 麦克风快捷键 静音快捷键 退出通话",
                "ショートカット キーボードショートカット キー設定 ホットキー ゲーム内 プッシュトゥトーク 押して話す 発言キー マイク切り替え 通話を退出",
            ],
            Self::Updates => [
                "atualizacoes atualizacao atualizar automatica automaticas instalar instalacao baixar download versao reiniciar adiar sair verificar github",
                "updates update automatic install installation download version restart postpone exit check",
                "actualizaciones actualizacion actualizar automatica instalar instalacion descargar version reiniciar aplazar salir buscar",
                "mises mise jour automatique installer installation telecharger version redemarrer reporter quitter verifier",
                "更新 自动更新 检查更新 下载更新 安装更新 版本 重启 退出时更新",
                "アップデート 更新 自動更新 更新を確認 ダウンロード インストール バージョン 再起動 終了時に更新",
            ],
            Self::Storage => [
                "armazenamento dados pasta servidores local mudar mover diretorio disco unidade historico arquivos localizacao limpar cache espaco tamanho imagens sons limite retencao dias copias fotos foto perfil baixar download automatico automaticamente compartilhar compartilhamento redistribuir membros autorizados miniaturas conectar soundboard efeitos sonoros",
                "storage data folder server servers location change move directory disk drive files history clear cache space size limit retention days copies photos profile download automatic automatically share sharing redistribute thumbnails sounds effects connect",
                "almacenamiento datos carpeta servidores ubicacion cambiar mover directorio disco archivos historial limpiar vaciar cache espacio limite dias copias fotos perfil descargar automaticamente compartir sonidos efectos",
                "stockage donnees dossier serveurs emplacement deplacer repertoire disque fichiers historique vider effacer cache espace limite jours copies photos profil telecharger automatiquement partager sons effets",
                "存储与数据 储存 服务器文件夹 文件夹位置 移动文件夹 磁盘空间 空间上限 文件缓存 清空缓存 清理缓存 删除缓存 图片缓存 下载头像 共享照片 音效下载 共享音效 缓存管理",
                "ストレージとデータ 保存先 サーバーフォルダー フォルダを移動 ディスク容量 ファイル キャッシュを消去 キャッシュを削除 キャッシュクリア 空き容量 使用容量 写真をダウンロード サウンドを共有",
            ],
            Self::Network => [
                "rede contribuicao contribuir minha internet p2p banda upload velocidade limites sem ilimitado percentual porcentagem adaptativo reduzir repasse mbps cota sessao dados ilimitada franquia mib gib video repassar assistir nunca ajuda trafego coleta metricas locais historico relatorios reconectar reconexao testar teste conexao diagnostico medicao latencia ping jitter variacao perda congestionamento",
                "network contribution bandwidth speed upload limit unlimited forwarding quota session data video traffic local metrics history reports reconnect reconnection connection test diagnostics latency packet loss congestion",
                "red contribucion ancho banda velocidad subida limite ilimitada reenvio cuota sesion datos video trafico metricas locales historial informes reconectar reconexion conexion prueba diagnostico medicao latencia perdida paquetes congestion",
                "reseau contribution bande passante debit envoi limite illimite relais transfert quota session donnees video trafic mesures locales historique rapports reconnexion connexion test diagnostic latence perte paquets congestion",
                "网络与贡献 网络设置 上传带宽 上传速度 上传限制 不限速 视频转发 流量 配额 每次会话 本地指标 连接历史记录 网络诊断 网络测试 测试连接 重新连接 延迟 丢包率 网络拥塞",
                "ネットワークと協力 帯域幅 アップロード 送信速度 速度制限 無制限 映像の転送 転送量 通信量 ローカルの測定値 接続履歴 接続テスト 再接続 診断 遅延 ジッター パケット損失",
            ],
            Self::Privacy => [
                "privacidade protecao seguranca criptografia chaves recuperar backup copia restaurar ip dispositivos relay bloqueio bloquear confianca verificar rotas locais",
                "privacy protection security encryption keys recovery restore backup devices relay block trust trusted verify routes",
                "privacidad proteccion seguridad cifrado claves recuperar copia restaurar dispositivos relay bloquear confianza verificar rutas",
                "confidentialite protection securite chiffrement cles recuperer sauvegarde restaurer appareils relais bloquer confiance verifier routes",
                "隐私 安全 加密 密钥 备份 恢复账户 恢复访问权限 设备管理 已授权设备 中继 屏蔽 信任 验证设备 路径",
                "プライバシー セキュリティ 暗号化 鍵 復元 バックアップ デバイス管理 リレー ブロック 信頼 確認 経路",
            ],
            Self::Appearance => [
                "aparencia cores cor paleta movimento animacao reduzir tema violeta",
                "appearance colors colour color palette motion animation animations reduce theme violet",
                "apariencia colores color paleta movimiento animacion reducir tema violeta",
                "apparence couleurs palette mouvement animations reduire theme violet",
                "外观 颜色 主题颜色 应用颜色 调色板 减少动态效果 减少动画 紫罗兰",
                "外観 テーマ カラー 色 アプリの色 パレット アニメーション 動きを減らす バイオレット",
            ],
            Self::Chat => [
                "chat mensagens texto tamanho fonte espaco compacto avatares emojis enviar enter nova linha digitando avisos discretos notificacoes computador mencoes todos",
                "chat messages text size font spacing compact avatars emojis send enter new line typing desktop alerts notifications mentions everyone",
                "chat mensajes texto tamano fuente espacio compacto avatares emojis enviar enter nueva linea escribiendo avisos escritorio notificaciones menciones todos",
                "discussion messages texte taille police espacement compact avatars emojis envoi entree ligne saisie alertes bureau notifications mentions tout le monde",
                "聊天 消息 文字大小 字体 行距 紧凑 头像 表情 发送 回车 换行 输入状态 桌面通知 提醒 提及 所有人",
                "チャット メッセージ 文字サイズ フォント 間隔 コンパクト アバター 絵文字 送信 改行 入力中 デスクトップ 通知 メンション 全員",
            ],
            Self::Language => [
                "idioma lingua linguagem traducao mudar sistema portugues ingles espanhol japones chines frances language",
                "language translation system change english portuguese spanish french chinese japanese",
                "idiomas lengua traduccion cambiar sistema portugues ingles espanol español frances chino japones",
                "langue traduction changer systeme portugais anglais espagnol francais chinois japonais",
                "语言 系统语言 更改语言 翻译 葡萄牙语 英语 西班牙语 法语 简体中文 日语",
                "言語 システムの言語 言語を変更 翻訳 ポルトガル語 英語 スペイン語 フランス語 中国語 日本語",
            ],
        }
    }
    // Build once for all sections. A search runs every frame while the
    // field is nonempty, including when moving through hits with the keyboard.
    fn terms(self) -> &'static [&'static str] {
        static INDEX: std::sync::OnceLock<std::collections::HashMap<Page, Vec<&str>>> =
            std::sync::OnceLock::new();
        let index = INDEX.get_or_init(|| {
            Page::ALL
                .into_iter()
                .map(|page| {
                    let mut terms: Vec<_> = page
                        .keywords()
                        .into_iter()
                        .flat_map(str::split_whitespace)
                        .collect();
                    terms.sort_unstable();
                    terms.dedup();
                    (page, terms)
                })
                .collect()
        });
        &index[&self]
    }

    fn rank(self, query: &str) -> Option<u8> {
        if query.is_empty() {
            return Some(0);
        }
        let title = search_key(self.title());
        if title.contains(query) {
            return Some(0);
        }
        let terms = self.terms();
        // Each word may refer to either a visible title or a control. Ignore
        // articles and prepositions in multi-word phrases, not during typing.
        let phrase = query.contains(' ');
        let mut rank = 1;
        for word in query.split_whitespace() {
            if (phrase && filler(word)) || title.split_whitespace().any(|part| part == word) {
                continue;
            }
            // Prefer exact control names to prefixes from another language
            // (e.g. Portuguese "eco" vs French "ecouter").
            let term = terms
                .get(terms.partition_point(|term| *term < word))
                .copied();
            if term == Some(word) {
                continue;
            }
            if title.contains(word) || term.is_some_and(|term| term.starts_with(word)) {
                rank = 2;
            } else {
                return None;
            }
        }
        Some(rank)
    }

    pub fn matches(self, query: &str) -> bool {
        self.rank(query).is_some()
    }

    pub fn first(query: &str) -> Option<Self> {
        // A broad volume search should find participant and game playback.
        // An explicit input or alert term instead takes the user to its page.
        let volume = query.split_whitespace().any(|word| {
            matches!(
                word,
                "volume" | "volumen" | "音量" | "音量調整" | "音量调节"
            )
        });
        if volume && Self::Output.matches(query) {
            return Some(Self::Output);
        }
        Self::ALL
            .into_iter()
            .filter_map(|page| page.rank(query).map(|rank| (rank, page)))
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, page)| page)
    }
}

fn filler(word: &str) -> bool {
    matches!(
        word,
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
            | "the"
            | "an"
            | "and"
            | "with"
            | "for"
            | "to"
            | "of"
            | "in"
            | "on"
            | "el"
            | "la"
            | "las"
            | "los"
            | "y"
            | "del"
            | "al"
            | "con"
            | "una"
            | "un"
            | "en"
            | "au"
            | "aux"
            | "du"
            | "et"
            | "des"
            | "ou"
            | "le"
            | "les"
            | "avec"
            | "une"
            | "d"
            | "l"
    )
}

/// Distinguish connection diagnostics from video forwarding in the network page.
pub(super) fn diagnostics(query: &str) -> bool {
    query.split_whitespace().any(|word| {
        [
            "metric",
            "metriq",
            "medicao",
            "mesure",
            "relatorio",
            "report",
            "rapport",
            "informe",
            "coleta",
            "recone",
            "reconne",
            "diagnost",
            "histor",
            "test",
            "prueba",
            "ping",
            "jitter",
            "latenc",
            "laten",
            "perda",
            "loss",
            "perdida",
            "perte",
            "congest",
            "本地指标",
            "连接历史",
            "网络诊断",
            "网络测试",
            "测试",
            "重新连接",
            "延迟",
            "丢包",
            "网络拥塞",
            "ローカルの測定",
            "接続履歴",
            "接続テスト",
            "再接続",
            "診断",
            "遅延",
            "ジッター",
            "パケット損失",
        ]
        .iter()
        .any(|stem| word.starts_with(stem))
    })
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
    #[test]
    fn translated_labels_and_control_names_work_across_language_changes() {
        // Keep this test independent of the process-wide language preference.
        for (page, names) in [
            (
                Page::Profile,
                [
                    "Nome de exibição",
                    "Profile picture",
                    "Nombre visible",
                    "Photo de profil",
                    "更换头像",
                    "ニックネーム",
                ],
            ),
            (
                Page::Mic,
                [
                    "Testar microfone",
                    "Noise cancellation",
                    "Aislamiento de ruido",
                    "Entrée audio",
                    "麦克风测试",
                    "マイクの音量",
                ],
            ),
            (
                Page::Voice,
                [
                    "Ganho automático",
                    "Echo cancellation",
                    "Ganancia automática",
                    "Annulation de l’écho",
                    "回声消除",
                    "エコーキャンセル",
                ],
            ),
            (
                Page::Output,
                [
                    "Volume do jogo",
                    "Voice volume",
                    "Volumen de la voz",
                    "Volume de sortie",
                    "游戏音量",
                    "ヘッドホン",
                ],
            ),
            (
                Page::Video,
                [
                    "Taxa de quadros",
                    "Share screen",
                    "Códec H.264",
                    "Partage d’écran",
                    "共享屏幕",
                    "画面共有",
                ],
            ),
            (
                Page::Sounds,
                [
                    "Mensagem privada",
                    "Notification sounds",
                    "Sonidos y avisos",
                    "Volume des alertes",
                    "提示音量",
                    "通知音量",
                ],
            ),
            (
                Page::Keys,
                [
                    "Apertar para falar",
                    "Hotkeys",
                    "Pulsar para hablar",
                    "Raccourcis clavier",
                    "按键说话",
                    "プッシュトゥトーク",
                ],
            ),
            (
                Page::Updates,
                [
                    "Atualizações",
                    "Automatic updates",
                    "Actualizar",
                    "Mises à jour",
                    "检查更新",
                    "アップデート",
                ],
            ),
            (
                Page::Storage,
                [
                    "Pasta dos servidores",
                    "Clear cache",
                    "Vaciar caché",
                    "Vider le cache",
                    "清理缓存",
                    "キャッシュを消去",
                ],
            ),
            (
                Page::Network,
                [
                    "Métricas locais",
                    "Connection history",
                    "Límite de subida",
                    "Débit limité",
                    "网络诊断",
                    "接続履歴",
                ],
            ),
            (
                Page::Privacy,
                [
                    "Privacidade",
                    "Encryption",
                    "Seguridad",
                    "Sauvegarde",
                    "备份",
                    "セキュリティ",
                ],
            ),
            (
                Page::Appearance,
                [
                    "Reduzir movimento",
                    "Reduce motion",
                    "Colores",
                    "Réduire les animations",
                    "减少动态效果",
                    "動きを減らす",
                ],
            ),
            (
                Page::Chat,
                [
                    "Tamanho do texto",
                    "Compact avatars",
                    "Texto compacto",
                    "Taille police",
                    "文字大小",
                    "文字サイズ",
                ],
            ),
            (
                Page::Language,
                [
                    "Idioma",
                    "System language",
                    "Español",
                    "Franc\u{327}ais",
                    "简体中文",
                    "日本語",
                ],
            ),
        ] {
            for name in names {
                let query = search_key(name);
                assert!(page.matches(&query), "{name}");
                assert_eq!(Page::first(&query), Some(page), "{name}");
            }
        }
    }

    #[test]
    fn diagnostics_opens_the_right_subtab_for_localized_queries() {
        for query in [
            "Histórico de conexão",
            "Local metrics",
            "Reconexión",
            "Diagnostic",
            "网络测试",
            "再接続",
        ] {
            let query = search_key(query);
            assert!(
                Page::Network.matches(&query) && diagnostics(&query),
                "{query}"
            );
        }
        for query in [
            "Repasse",
            "Upload limit",
            "Reenvío",
            "Bande passante",
            "上传带宽",
            "送信速度",
        ] {
            let query = search_key(query);
            assert!(
                Page::Network.matches(&query) && !diagnostics(&query),
                "{query}"
            );
        }
    }

    #[test]
    fn empty_query_and_partial_terms_stay_navigable() {
        for page in Page::ALL {
            assert!(page.matches(""));
        }
        for word in [
            "foNes de ouvi",
            "Headph",
            "Auricu",
            "Écouteu",
            "耳机",
            "ヘッド",
        ] {
            assert_eq!(Page::first(&search_key(word)), Some(Page::Output), "{word}");
        }
        assert_eq!(Page::first("microphone backup"), None);
    }
}
