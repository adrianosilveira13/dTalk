import {merge, modes, groups, summarize, delivery, parseCsv} from "./analise.mjs";
import {timeline, duration, chartLanguage} from "./grafico.mjs";
import {example} from "./exemplo.mjs";

const $ = id => document.getElementById(id);
const product = document.title.split(" · ").at(-1);
const files = $("files"), drop = $("drop"), app = $("report");
const build = $("build"), mode = $("mode"), which = $("which");
let database = new Map(), selected = [], demo = false, busy = false, comparing = false;
let format, language = 0;
// Same order as the offline language picker. No request or stored preference.
const dictionary = new Map([
  ["Neste PC", "On this PC", "En este PC", "Sur ce PC", "本机", "この PC"],
  ["Arraste os arquivos JSON ou CSV", "Drop JSON or CSV files here", "Arrastra aquí los archivos JSON o CSV", "Déposez les fichiers JSON ou CSV ici", "将 JSON 或 CSV 文件拖到此处", "JSON または CSV をここにドロップ"],
  ["Abra uma ou mais exportações do Manga. A análise é feita neste computador.", "Open one or more Manga exports. Analysis runs on this computer.", "Abre una o varias exportaciones de Manga. El análisis se hace en este equipo.", "Ouvrez un ou plusieurs exports de Manga. L’analyse se fait sur cet ordinateur.", "打开一个或多个 Manga 导出文件。分析在本机完成。", "Manga の書き出しファイルを 1 つ以上開いてください。この PC で分析します。"],
  ["Escolher arquivos", "Choose files", "Elegir archivos", "Choisir des fichiers", "选择文件", "ファイルを選択"],
  ["Ver exemplo", "View example", "Ver ejemplo", "Voir un exemple", "查看示例", "例を見る"],
  ["Ative no Manga", "Enable in Manga", "Actívalo en Manga", "Activez les mesures dans Manga", "在 Manga 中启用", "Manga で有効にする"],
  ["Em Rede e contribuição, ative as métricas no servidor que deseja medir.", "In Network and contribution, turn on metrics for the server you want to measure.", "En Red y contribución, activa las métricas del servidor que quieras medir.", "Dans Réseau et contribution, activez les mesures pour le serveur à analyser.", "在“网络与贡献”中为要测量的服务器启用指标。", "「ネットワークと協力」で測定したいサーバーの測定を有効にしてください。"],
  ["Marque uma falha", "Mark an issue", "Marca un fallo", "Signalez un problème", "标记故障", "問題を記録する"],
  ["Durante a chamada, marque um problema de voz, vídeo ou conexão.", "During a call, mark any voice, video or connection issue.", "Durante la llamada, marca cualquier fallo de voz, vídeo o conexión.", "Pendant l’appel, signalez un problème de voix, de vidéo ou de connexion.", "在通话中标记语音、视频或连接故障。", "通話中に音声、映像、接続の問題を記録できます。"],
  ["Exporte para analisar", "Export for analysis", "Exporta para analizar", "Exportez pour analyser", "导出并分析", "分析用に書き出す"],
  ["Em Métricas locais, escolha uma ou mais sessões e use Exportar JSON e CSV.", "In Local metrics, choose one or more sessions and select Export JSON and CSV.", "En Métricas locales, elige una o más sesiones y selecciona Exportar JSON y CSV.", "Dans Mesures locales, sélectionnez une ou plusieurs sessions et choisissez Exporter en JSON et CSV.", "在“本地指标”中选择一个或多个会话，然后点击“导出 JSON 和 CSV”。", "「ローカルの測定値」でセッションを 1 つ以上選び、「JSON と CSV を書き出す」を選択してください。"],
  ["Como interpretar os dados ↗", "How to read the data (PT) ↗", "Cómo interpretar los datos (PT) ↗", "Lire les données (PT) ↗", "如何解读数据（葡萄牙语）↗", "データの見方（ポルトガル語）↗"],
  ["Limpar painel", "Clear dashboard", "Limpiar panel", "Vider le tableau", "清空面板", "パネルをクリア"],
  ["Os dados são fictícios. Ao abrir uma exportação, suas medições substituem o exemplo.", "This is sample data. Opening an export replaces it with your measurements.", "Son datos ficticios. Al abrir una exportación, tus mediciones sustituyen al ejemplo.", "Ces données sont fictives. L’ouverture d’un export les remplace par vos mesures.", "这是示例数据。打开导出文件后会用你的测量数据替换示例。", "これは架空のデータです。書き出しファイルを開くと自分の測定値に置き換わります。"],
  ["Versão", "Version", "Versión", "Version", "版本", "バージョン"],
  ["Política", "Policy", "Política", "Politique", "策略", "ポリシー"],
  ["Linha do tempo", "Timeline", "Cronología", "Chronologie", "时间线", "タイムライン"],
  ["Comparar sessões", "Compare sessions", "Comparar sesiones", "Comparer les sessions", "比较会话", "セッションを比較"],
  ["Selecione pelo menos duas sessões nos filtros para comparar.", "Include at least two sessions in the filters to compare them.", "Incluye al menos dos sesiones en los filtros para comparar.", "Sélectionnez au moins deux sessions dans les filtres pour les comparer.", "请在筛选条件中至少包含两个会话以便比较。", "比較するには、フィルターで 2 つ以上のセッションを選んでください。"],
  ["Inverter A e B", "Swap A and B", "Intercambiar A y B", "Inverser A et B", "交换 A 和 B", "A と B を入れ替え"],
  ["As taxas consideram intervalos com a mesma atividade, formato e distribuição. Um traço indica dados insuficientes.", "Rates use intervals with matching activity, format and distribution. A dash means there isn’t enough data.", "Las tasas usan intervalos con la misma actividad, formato y distribución. Un guion indica datos insuficientes.", "Les taux utilisent les intervalles dont l’activité, le format et la distribution sont identiques. Un tiret indique des données insuffisantes.", "速率只统计活动、格式和分发方式相同的时间段。短横线表示数据不足。", "レートは活動、形式、配信方法が同じ区間から算出します。データ不足は横線で表示します。"],
  ["Entenda a comparação.", "About the comparison (PT).", "Sobre la comparación (PT).", "Comprendre la comparaison (PT).", "了解比较方式（葡萄牙语）。", "比較の詳細（ポルトガル語）。"],
  ["Por versão e política", "By version and policy", "Por versión y política", "Par version et politique", "按版本和策略", "バージョンとポリシー別"],
  ["Salvar resumo CSV", "Save CSV summary", "Guardar resumen CSV", "Enregistrer le résumé CSV", "保存 CSV 摘要", "CSV で概要を保存"],
  ["Uma exportação pode conter várias sessões. Cada arquivo novo reinicia a numeração. Cópias idênticas contam uma vez. Versões parciais de uma sessão anônima podem contar separadamente.", "An export can contain multiple sessions. Numbering restarts in each file. Identical copies count once. Partial copies of an anonymous session may count separately.", "Una exportación puede contener varias sesiones. Cada archivo reinicia la numeración. Las copias idénticas cuentan una vez. Las copias parciales de una sesión anónima pueden contarse por separado.", "Un export peut contenir plusieurs sessions. La numérotation reprend dans chaque fichier. Les copies identiques comptent une fois. Les copies partielles d’une session anonyme peuvent compter séparément.", "导出文件可包含多个会话。每个文件都从头编号。相同副本只计一次，匿名会话的不同片段可能会分别计数。", "1 つの書き出しに複数のセッションを含められます。番号はファイルごとに振り直します。同じコピーは 1 回だけ、匿名セッションの一部は別々に数える場合があります。"],
  ["Detalhes do grupo selecionado", "Selected group details", "Detalles del grupo seleccionado", "Détails du groupe sélectionné", "所选组详情", "選択したグループの詳細"],
  ["Os maiores p95 são os piores intervalos amostrados. A economia de upload é uma estimativa na origem.", "The highest p95 values show the worst sampled intervals. Upload savings are estimated at the source.", "Los p95 más altos indican los peores intervalos medidos. El ahorro de subida se estima en el origen.", "Les p95 les plus élevés indiquent les pires intervalles mesurés. L’économie de débit montant est estimée à la source.", "最高 p95 值表示采样中最差的时间段。节省的上传量由源端估算。", "p95 の最大値は測定対象の最も条件が悪い区間を示します。削減したアップロード量は配信元での推定値です。"],
  ["Confira as fórmulas e os limites da coleta.", "See formulas and collection limits (PT).", "Consulta las fórmulas y los límites de recopilación (PT).", "Voir les formules et limites de collecte (PT).", "查看公式和收集限制（葡萄牙语）。", "算出式と収集の制限（ポルトガル語）。"],
  ["Os arquivos ficam na memória desta aba. Limpar o painel ou fechar a aba libera os dados e preserva os registros do aplicativo.", "Files stay in this tab’s memory. Clearing the dashboard or closing the tab releases the data and keeps the app’s records intact.", "Los archivos quedan en la memoria de esta pestaña. Limpiar el panel o cerrar la pestaña libera los datos y conserva los registros de la aplicación.", "Les fichiers restent en mémoire dans cet onglet. Vider le tableau ou fermer l’onglet libère les données et conserve les enregistrements de l’application.", "文件只保留在此标签页的内存中。清空面板或关闭标签页会释放数据，应用中的记录保持不变。", "ファイルはこのタブのメモリ内に保持します。パネルをクリアするかタブを閉じるとデータが解放され、アプリの記録は保持されます。"],
  ["Idioma", "Language", "Idioma", "Langue", "语言", "言語"],
  ["Visualização", "View", "Vista", "Affichage", "视图", "表示"],
  ["Sessão", "Session", "Sesión", "Session", "会话", "セッション"],
  ["Indicador", "Metric", "Indicador", "Indicateur", "指标", "指標"],
  ["Gráfico da sessão escolhida", "Selected session chart", "Gráfico de la sesión elegida", "Graphique de la session choisie", "所选会话图表", "選択したセッションのグラフ"],
  ["Explorar o momento da sessão", "Explore the session timeline", "Explorar la cronología de la sesión", "Parcourir la chronologie de la session", "浏览会话时间线", "セッション内の時刻を探索"],
  ["Sessão A", "Session A", "Sesión A", "Session A", "会话 A", "セッション A"],
  ["Sessão B", "Session B", "Sesión B", "Session B", "会话 B", "セッション B"],
  ["Diferenças entre as duas sessões", "Differences between both sessions", "Diferencias entre ambas sesiones", "Différences entre les deux sessions", "两个会话的差异", "2 つのセッションの違い"],
  ["Comparação entre versões e políticas", "Version and policy comparison", "Comparación de versiones y políticas", "Comparaison par version et politique", "版本和策略比较", "バージョンとポリシーの比較"],
  ["{} sessões", "{} sessions", "{} sesiones", "{} sessions", "{} 个会话", "{} セッション"],
  ["{} de coleta", "{} recorded", "{} de recopilación", "{} de collecte", "记录时长 {}", "収集時間 {}"],
  ["Maior p95 de latência", "Highest p95 latency", "Latencia p95 máxima", "Latence p95 maximale", "最高 p95 延迟", "最大 p95 遅延"],
  ["Ida e volta no pior intervalo", "Worst interval round trip", "Ida y vuelta en el peor intervalo", "Aller-retour du pire intervalle", "最差时段的往返时间", "最も遅い区間の往復時間"],
  ["Perdas QUIC", "QUIC loss", "Pérdidas QUIC", "Pertes QUIC", "QUIC 丢包率", "QUIC 損失率"],
  ["Pacotes perdidos no transporte", "Packets lost in transit", "Paquetes perdidos en tránsito", "Paquets perdus en transit", "传输中丢失的数据包", "転送中に失われたパケット"],
  ["Em voz com o grupo", "In group voice", "En voz con el grupo", "Voix en groupe", "群组语音时长", "グループ通話時間"],
  ["Estimativa somada por sessão", "Estimate across sessions", "Estimación total por sesión", "Estimation cumulée des sessions", "各会话估算值合计", "全セッションの推定合計"],
  ["Falhas marcadas", "Issues marked", "Fallos marcados", "Problèmes signalés", "已标记的故障", "記録された問題"],
  ["Voz, vídeo e conexão", "Voice, video and connection", "Voz, vídeo y conexión", "Voix, vidéo et connexion", "语音、视频和连接", "音声、映像、接続"],
  ["Pico de pessoas em voz", "Peak voice participants", "Máximo de participantes en voz", "Pic de participants vocaux", "语音人数峰值", "最大通話参加人数"],
  ["Diretas por tempo de conexão", "Direct share of connection time", "Conexión directa por tiempo", "Part du temps en direct", "直连时长占比", "接続時間に占める直接接続の割合"],
  ["Mudanças para relay / para direta", "Switches to relay / direct", "Cambios a relay / directa", "Passages en relais / en direct", "切换到中继 / 直连", "リレー / 直接接続への切り替え"],
  ["Reconexões / mudanças de coordenação", "Reconnects / coordinator changes", "Reconexiones / cambios de coordinador", "Reconnexions / changements de coordinateur", "重连 / 协调者变更", "再接続 / コーディネーター変更"],
  ["Maior tempo para detectar a saída", "Longest departure detection time", "Mayor tiempo en detectar la salida", "Délai maximal de détection d’un départ", "检测离开的最长耗时", "退出検出の最大時間"],
  ["Maior variação da voz p95", "Highest p95 voice jitter", "Variación p95 máxima de voz", "Gigue vocale p95 maximale", "最高 p95 语音抖动", "最大 p95 音声ジッター"],
  ["Maior intervalo entre blocos de voz", "Longest gap between voice blocks", "Mayor intervalo entre bloques de voz", "Intervalle maximal entre blocs de voix", "最长语音块间隔", "音声ブロックの最大間隔"],
  ["Blocos de voz ausentes", "Missing voice blocks", "Bloques de voz ausentes", "Blocs de voix manquants", "缺失的语音块", "欠落した音声ブロック"],
  ["Voz reordenada / reconstruída", "Voice reordered / reconstructed", "Voz reordenada / reconstruida", "Voix réordonnée / reconstruite", "重排 / 重建的语音块", "並べ替え / 再構成した音声"],
  ["Blocos atrasados ou repetidos", "Late or duplicate blocks", "Bloques tardíos o repetidos", "Blocs tardifs ou en double", "延迟或重复的数据块", "遅延または重複したブロック"],
  ["Perdas informadas pelo QUIC", "Loss reported by QUIC", "Pérdidas informadas por QUIC", "Pertes signalées par QUIC", "QUIC 报告的丢包率", "QUIC の報告損失率"],
  ["Marcas de voz / vídeo / conexão", "Voice / video / connection marks", "Marcas de voz / vídeo / conexión", "Signalements voix / vidéo / connexion", "语音 / 视频 / 连接标记", "音声 / 映像 / 接続の記録数"],
  ["Enviado / recebido", "Sent / received", "Enviado / recibido", "Envoyé / reçu", "发送 / 接收", "送信 / 受信"],
  ["Vídeo enviado na origem", "Video sent by source", "Vídeo enviado en origen", "Vidéo envoyée à la source", "源端发送的视频", "配信元から送信した映像"],
  ["Upload evitado", "Upload saved", "Subida ahorrada", "Envoi économisé", "节省的上传量", "削減したアップロード量"],
  ["Vídeo repassado a outros", "Video forwarded to others", "Vídeo reenviado a otros", "Vidéo relayée aux autres", "转发给他人的视频", "ほかの人に転送した映像"],
  ["Quadros recebidos / decodificados", "Frames received / decoded", "Fotogramas recibidos / decodificados", "Images reçues / décodées", "接收 / 解码的帧", "受信 / デコードしたフレーム"],
  ["Maior trânsito do vídeo p95", "Highest p95 video transit", "Tránsito p95 máximo de vídeo", "Transit vidéo p95 maximal", "最高 p95 视频传输时长", "最大 p95 映像転送時間"],
  ["Maior espera pela primeira imagem", "Longest wait for the first frame", "Mayor espera del primer fotograma", "Attente maximale de la première image", "最长首帧等待时间", "最初のフレームまでの最大待ち時間"],
  ["Maior intervalo entre imagens", "Longest gap between frames", "Mayor intervalo entre fotogramas", "Intervalle maximal entre images", "最长帧间隔", "フレームの最大間隔"],
  ["Intervalos de vídeo acima de 500 ms", "Video gaps over 500 ms", "Intervalos de vídeo de más de 500 ms", "Intervalles vidéo de plus de 500 ms", "超过 500 毫秒的视频间隔", "500 ms を超える映像の間隔"],
  ["Trocas após falha de repasse", "Switches after forwarding failures", "Cambios tras fallos de reenvío", "Changements après échec de relais", "转发失败后切换次数", "転送失敗後の切り替え"],
  ["Descartes de fila", "Queue drops", "Descartes de cola", "Rejets en file d’attente", "队列丢弃数", "キューで破棄した数"],
  ["Pico de CPU / memória da janela", "Peak window CPU / memory", "Pico de CPU / memoria de la ventana", "Pic de CPU / mémoire de la fenêtre", "窗口 CPU / 内存峰值", "ウィンドウの最大 CPU / メモリ"],
  ["Sessões", "Sessions", "Sesiones", "Sessions", "会话", "セッション"],
  ["Em grupo", "In group", "En grupo", "En groupe", "群组时长", "グループ内"],
  ["Diretas", "Direct", "Directas", "Directes", "直连", "直接接続"],
  ["Pior p95", "Worst p95", "Peor p95", "Pire p95", "最差 p95", "最悪の p95"],
  ["Lacunas de voz", "Voice gaps", "Huecos de voz", "Lacunes vocales", "语音缺失率", "音声欠落率"],
  ["Duração", "Duration", "Duración", "Durée", "时长", "時間"],
  ["Formatos observados", "Observed formats", "Formatos observados", "Formats observés", "观察到的格式", "確認された形式"],
  ["Segundos transmitindo com público", "Seconds streaming to viewers", "Segundos transmitiendo a espectadores", "Secondes de diffusion avec public", "有观众时的直播秒数", "視聴者がいる配信時間（秒）"],
  ["Espectadores em média", "Average viewers", "Media de espectadores", "Spectateurs en moyenne", "平均观众人数", "平均視聴者数"],
  ["Tempo com repasse planejado", "Time with planned forwarding", "Tiempo con reenvío previsto", "Temps avec relais prévu", "计划转发时长占比", "転送を計画した時間の割合"],
  ["Upload de vídeo na origem (Mbps)", "Source video upload (Mbps)", "Subida de vídeo en origen (Mbps)", "Débit vidéo montant à la source (Mbit/s)", "源端视频上传（Mbps）", "配信元の映像アップロード（Mbps）"],
  ["Upload na origem por espectador (Mbps)", "Source upload per viewer (Mbps)", "Subida en origen por espectador (Mbps)", "Débit montant à la source par spectateur (Mbit/s)", "源端每位观众上传（Mbps）", "視聴者ごとの配信元アップロード（Mbps）"],
  ["Quadros produzidos por segundo", "Frames produced per second", "Fotogramas producidos por segundo", "Images produites par seconde", "每秒生成帧数", "毎秒の生成フレーム数"],
  ["Segundos assistindo", "Seconds watching", "Segundos de visualización", "Secondes de visionnage", "观看秒数", "視聴時間（秒）"],
  ["Quadros decodificados por segundo", "Frames decoded per second", "Fotogramas decodificados por segundo", "Images décodées par seconde", "每秒解码帧数", "毎秒のデコードフレーム数"],
  ["Maior p95 de ida e volta (ms)", "Highest p95 round trip (ms)", "Ida y vuelta p95 máxima (ms)", "Aller-retour p95 maximal (ms)", "最高 p95 往返时间（毫秒）", "最大 p95 往復時間（ms）"],
  ["Maior p95 de trânsito do vídeo (ms)", "Highest p95 video transit (ms)", "Tránsito p95 máximo de vídeo (ms)", "Transit vidéo p95 maximal (ms)", "最高 p95 视频传输时间（毫秒）", "最大 p95 映像転送時間（ms）"],
  ["Rotas diretas", "Direct routes", "Rutas directas", "Routes directes", "直连路由", "直接経路"],
  ["Maior espera pela primeira imagem (ms)", "Longest wait for first frame (ms)", "Mayor espera del primer fotograma (ms)", "Attente maximale de la première image (ms)", "最长首帧等待时间（毫秒）", "最初のフレームまでの最大待ち時間（ms）"],
  ["Maior intervalo entre imagens (ms)", "Longest gap between frames (ms)", "Mayor intervalo entre fotogramas (ms)", "Intervalle maximal entre images (ms)", "最长帧间隔（毫秒）", "フレームの最大間隔（ms）"],
  ["Maior intervalo entre blocos de voz (ms)", "Longest gap between voice blocks (ms)", "Mayor intervalo entre bloques de voz (ms)", "Intervalle maximal entre blocs de voix (ms)", "最长语音块间隔（毫秒）", "音声ブロックの最大間隔（ms）"],
  ["Mudanças de rota direta para relay", "Direct-to-relay switches", "Cambios de directa a relay", "Passages du direct au relais", "从直连切换到中继", "直接接続からリレーへの切り替え"],
  ["Mudanças de relay para rota direta", "Relay-to-direct switches", "Cambios de relay a directa", "Passages du relais au direct", "从中继切换到直连", "リレーから直接接続への切り替え"],
  ["Os formatos de vídeo variaram.", "Video formats varied.", "Los formatos de vídeo variaron.", "Les formats vidéo ont varié.", "视频格式有变化。", "映像形式が異なります。"],
  ["As audiências diferem. Confira o upload por espectador.", "Audience sizes differ. Check upload per viewer.", "El tamaño del público cambia. Comprueba la subida por espectador.", "La taille du public diffère. Vérifiez le débit montant par spectateur.", "观众人数不同。请查看每位观众的上传量。", "視聴者数が異なります。視聴者ごとのアップロード量を確認してください。"],
  ["Uma sessão já ultrapassou o período de retenção.", "A session exceeded the retention period.", "Una sesión superó el plazo de conservación.", "Une session a dépassé la durée de conservation.", "一个会话已超过保留期限。", "保持期間を超えたセッションがあります。"],
  ["Uma sessão não tem duas amostras seguidas de vídeo comparáveis.", "A session lacks two consecutive comparable video samples.", "Una sesión no tiene dos muestras de vídeo comparables seguidas.", "Une session n’a pas deux échantillons vidéo comparables consécutifs.", "一个会话缺少两个连续可比较的视频样本。", "連続する比較可能な映像サンプルが 2 つ揃わないセッションがあります。"],
  ["Sessão {}", "Session {}", "Sesión {}", "Session {}", "会话 {}", "セッション {}"],
  ["Todas", "All", "Todas", "Toutes", "全部", "すべて"],
  ["Qualidade das chamadas", "Call quality", "Calidad de las llamadas", "Qualité des appels", "通话质量", "通話品質"],
  ["Métricas das chamadas", "Call metrics", "Métricas de llamadas", "Mesures des appels", "通话指标", "通話の測定値"],
  ["Demonstração · dados fictícios", "Demo · sample data", "Demostración · datos ficticios", "Démo · données fictives", "演示 · 示例数据", "デモ · 架空のデータ"],
  ["Arquivos locais", "Local files", "Archivos locales", "Fichiers locaux", "本地文件", "ローカルファイル"],
  ["Abrir meus dados", "Open my data", "Abrir mis datos", "Ouvrir mes données", "打开我的数据", "自分のデータを開く"],
  ["Adicionar arquivos", "Add files", "Añadir archivos", "Ajouter des fichiers", "添加文件", "ファイルを追加"],
  ["Lendo arquivos neste computador…", "Reading files on this computer…", "Leyendo archivos en este equipo…", "Lecture des fichiers sur cet ordinateur…", "正在读取此电脑上的文件…", "この PC のファイルを読み込んでいます…"],
  ["Abra até 100 arquivos e 256 MiB de cada vez.", "Open up to 100 files and 256 MiB at a time.", "Abre hasta 100 archivos y 256 MiB a la vez.", "Ouvrez jusqu’à 100 fichiers et 256 Mio à la fois.", "一次最多打开 100 个文件，总大小不超过 256 MiB。", "一度に開けるのは 100 ファイル、合計 256 MiB までです。"],
  ["Escolha arquivos JSON ou CSV exportados pelo Manga.", "Choose JSON or CSV files exported by Manga.", "Elige archivos JSON o CSV exportados por Manga.", "Sélectionnez des fichiers JSON ou CSV exportés par Manga.", "请选择由 Manga 导出的 JSON 或 CSV 文件。", "Manga でエクスポートした JSON または CSV ファイルを選択してください。"],
  ["Não foi possível ler o JSON. Exporte novamente no Manga.", "Could not read the JSON. Export it again in Manga.", "No se pudo leer el JSON. Vuelve a exportarlo en Manga.", "Impossible de lire le JSON. Exportez-le à nouveau dans Manga.", "无法读取 JSON。请在 Manga 中重新导出。", "JSON を読み込めません。Manga でもう一度エクスポートしてください。"],
  ["Use um arquivo JSON ou CSV completo, exportado pelo Manga.", "Use a complete JSON or CSV file exported by Manga.", "Usa un archivo JSON o CSV completo exportado por Manga.", "Utilisez un fichier JSON ou CSV complet exporté par Manga.", "请使用 Manga 导出的完整 JSON 或 CSV 文件。", "Manga でエクスポートした完全な JSON または CSV ファイルを使用してください。"],
  ["Latência", "Latency", "Latencia", "Latence", "延迟", "遅延"],
  ["Ida e volta p95", "Round trip p95", "Ida y vuelta p95", "Aller-retour p95", "往返时间 p95", "往復時間 p95"],
  ["Ida e volta p50", "Round trip p50", "Ida y vuelta p50", "Aller-retour p50", "往返时间 p50", "往復時間 p50"],
  ["Cada ponto resume o tempo de ida e volta dos pares naquele intervalo. Uma lacuna significa que não houve medição.", "Each point summarizes peer round-trip times during that interval. A gap means there was no measurement.", "Cada punto resume los tiempos de ida y vuelta entre pares durante ese intervalo. Un hueco indica que no hubo medición.", "Chaque point résume les temps d’aller-retour entre pairs pendant cet intervalle. Un vide indique une absence de mesure.", "每个点汇总该时间段内节点间的往返时间。空白表示没有测量数据。", "各点はその区間のピア間の往復時間をまとめたものです。空白は測定がなかったことを示します。"],
  ["Vídeo", "Video", "Vídeo", "Vidéo", "视频", "映像"],
  ["Decodificado", "Decoded", "Decodificado", "Décodé", "已解码", "デコード済み"],
  ["Enviado", "Sent", "Enviado", "Envoyé", "已发送", "送信済み"],
  ["Um zero também pode indicar que não havia transmissão ativa para receber ou enviar.", "A zero can also mean there was no active stream to receive or send.", "Un cero también puede indicar que no había una transmisión activa para recibir o enviar.", "Un zéro peut aussi indiquer qu’il n’y avait aucun flux actif à recevoir ou à envoyer.", "零也可能表示当时没有正在接收或发送的流。", "ゼロは受信または送信中の配信がなかった場合にも表示されます。"],
  ["Tráfego", "Traffic", "Tráfico", "Trafic", "流量", "通信量"],
  ["Upload", "Upload", "Subida", "Envoi", "上传", "アップロード"],
  ["Download", "Download", "Descarga", "Réception", "下载", "ダウンロード"],
  ["Taxa média do tráfego do protocolo em cada intervalo, incluindo repasse e controle. Não inclui os cabeçalhos do transporte.", "Average protocol traffic rate in each interval, including forwarding and control messages. Excludes transport headers.", "Tasa media de tráfico del protocolo en cada intervalo, incluidos el reenvío y los mensajes de control. Excluye las cabeceras de transporte.", "Débit moyen du protocole par intervalle, transferts et messages de contrôle compris. Les en-têtes de transport sont exclus.", "各时段的协议平均流量速率，包含转发和控制消息，不含传输层标头。", "各区間のプロトコルの平均通信速度です。転送と制御メッセージを含み、トランスポートヘッダーを除きます。"],
  ["Rotas", "Routes", "Rutas", "Routes", "路由", "経路"],
  ["Relay", "Relay", "Relé", "Relais", "中继", "リレー"],
  ["Contagem de conexões com rota conhecida no fim da amostra. As conexões em negociação ficam de fora.", "Number of connections with a known route at the end of the sample. Excludes connections still being negotiated.", "Número de conexiones con ruta conocida al final de la muestra. Excluye las conexiones en negociación.", "Nombre de connexions dont la route est connue à la fin de l’échantillon. Les connexions en cours de négociation sont exclues.", "样本结束时路由已知的连接数，不包括仍在协商的连接。", "サンプル終了時に経路が判明している接続数です。交渉中の接続は含まれません。"],
  ["Voz", "Voice", "Voz", "Voix", "语音", "音声"],
  ["Percentual de blocos de voz ausentes estimado pelas sequências recebidas. Trechos sem áudio ficam em branco.", "Estimated percentage of missing voice blocks based on received sequences. Intervals without audio are blank.", "Porcentaje estimado de bloques de voz perdidos según las secuencias recibidas. Los intervalos sin audio quedan en blanco.", "Pourcentage estimé de blocs de voix perdus d’après les séquences reçues. Les intervalles sans audio restent vides.", "根据收到的序列估算的语音块丢失百分比。无音频的时段留空。", "受信したシーケンスから推定した音声ブロックの欠落率です。音声のない区間は空白になります。"],
  ["Variação e trânsito", "Jitter and transit", "Variación y tránsito", "Gigue et transit", "抖动与传输时间", "ジッターと転送時間"],
  ["Variação da voz p95", "Voice jitter p95", "Variación de voz p95", "Gigue de la voix p95", "语音抖动 p95", "音声ジッター p95"],
  ["Trânsito do vídeo p95", "Video transit p95", "Tránsito de vídeo p95", "Transit vidéo p95", "视频传输时间 p95", "映像転送時間 p95"],
  ["A estimativa do vídeo usa a diferença entre relógios e termina antes da decodificação.", "The video estimate uses the clock offset and ends before decoding.", "La estimación de vídeo usa la diferencia entre relojes y termina antes de la decodificación.", "L’estimation vidéo utilise le décalage des horloges et s’arrête avant le décodage.", "视频估算使用时钟偏差，截止于解码之前。", "映像の推定には時計のずれを使い、デコード前までの時間を測定します。"],
  ["CPU da janela", "Window CPU", "CPU de la ventana", "CPU de la fenêtre", "窗口 CPU", "ウィンドウの CPU"],
  ["O processo do FFmpeg e outros programas ficam fora desta leitura.", "This reading excludes the FFmpeg process and other programs.", "Esta lectura excluye el proceso de FFmpeg y otros programas.", "Cette mesure exclut le processus FFmpeg et les autres programmes.", "此读数不包括 FFmpeg 进程和其他程序。", "この値には FFmpeg プロセスと他のプログラムは含まれません。"],
  ["Memória", "Memory", "Memoria", "Mémoire", "内存", "メモリ"],
  ["Memória da janela", "Window memory", "Memoria de la ventana", "Mémoire de la fenêtre", "窗口内存", "ウィンドウのメモリ"],
  ["Memória residente do processo da janela no final da amostra.", "Resident memory of the window process at the end of the sample.", "Memoria residente del proceso de la ventana al final de la muestra.", "Mémoire résidente du processus de la fenêtre à la fin de l’échantillon.", "样本结束时窗口进程的常驻内存。", "サンプル終了時のウィンドウプロセスの常駐メモリです。"],
  ["Decodificação", "Decoding", "Decodificación", "Décodage", "解码", "デコード"],
  ["Espera pela primeira imagem", "Wait for first frame", "Espera del primer fotograma", "Attente de la première image", "首帧等待时间", "最初のフレームまでの待ち時間"],
  ["Máximos por amostra no espectador. A espera começa ao acompanhar uma transmissão nova. Intervalos contam quando a imagem seguinte fica pronta no mesmo vídeo. Um traço indica ausência de medida.", "Maximum values per sample on the viewer’s side. Waiting starts when joining a new stream. Intervals measure the time until the next frame is ready in the same video. A dash means no measurement.", "Máximos por muestra en el espectador. La espera empieza al unirse a una nueva transmisión. Los intervalos miden el tiempo hasta que el siguiente fotograma está listo en el mismo vídeo. Una raya indica que no hay medición.", "Maximums par échantillon côté spectateur. L’attente commence à l’ouverture d’une nouvelle diffusion. Les intervalles mesurent le délai jusqu’à l’image suivante de la même vidéo. Un tiret indique une absence de mesure.", "观众端每个样本的最大值。等待时间从开始观看新直播时算起。间隔表示同一视频中下一帧就绪所需的时间。短横线表示未测量。", "視聴側でのサンプルごとの最大値です。新しい配信の視聴開始から待ち時間を測り、同じ映像の次のフレームが用意できるまでの時間を間隔として測ります。ダッシュは未測定を示します。"],
  ["Intervalos de voz", "Voice intervals", "Intervalos de voz", "Intervalles de voix", "语音间隔", "音声間隔"],
  ["Maior intervalo entre blocos", "Longest gap between blocks", "Mayor intervalo entre bloques", "Intervalle maximal entre blocs", "最长块间隔", "ブロック間の最長間隔"],
  ["Maior espera entre dois blocos de voz decodificados da mesma pessoa com o microfone ativo. Inclui pausas na origem. Não mede a saída no fone.", "Longest wait between two decoded voice blocks from the same person with the mic on. Includes pauses at the source. Does not measure headphone output.", "Mayor espera entre dos bloques de voz decodificados de la misma persona con el micrófono activo. Incluye pausas en el origen. No mide la salida de los auriculares.", "Attente maximale entre deux blocs de voix décodés d’une même personne avec le micro actif. Les pauses à la source sont incluses. La sortie du casque n’est pas mesurée.", "同一人在麦克风开启时两个已解码语音块之间的最长等待时间。包含发送端停顿，不测量耳机输出。", "同じ人のマイクがオンの間にデコードされた音声ブロック間の最長待ち時間です。送信側の無音時間も含みます。ヘッドホンの出力は測定しません。"],
  ["Mudanças de rota", "Route changes", "Cambios de ruta", "Changements de route", "路由切换", "経路の変更"],
  ["Direta para relay", "Direct to relay", "Directa a relé", "Direct vers relais", "直连转中继", "直接からリレー"],
  ["Relay para direta", "Relay to direct", "Relé a directa", "Relais vers direct", "中继转直连", "リレーから直接"],
  ["Trocas observadas em uma mesma conexão QUIC. A primeira rota observada e as reconexões ficam de fora.", "Changes observed on a single QUIC connection. Excludes the initial route and reconnections.", "Cambios observados en una misma conexión QUIC. Excluye la ruta inicial y las reconexiones.", "Changements observés sur une même connexion QUIC. La route initiale et les reconnexions sont exclues.", "在同一 QUIC 连接中观察到的切换，不包括初始路由和重新连接。", "同じ QUIC 接続で観測した変更です。初回の経路と再接続は含まれません。"],
  ["Entrega de voz", "Voice delivery", "Entrega de voz", "Réception de la voix", "语音传输", "音声配信"],
  ["Reordenados", "Reordered", "Reordenados", "Réordonnés", "已重排", "並べ替え"],
  ["Reconstruídos", "Reconstructed", "Reconstruidos", "Reconstruits", "已重建", "復元"],
  ["Atrasados ou repetidos", "Late or repeated", "Tardíos o repetidos", "Tardifs ou répétés", "迟到或重复", "遅延または重複"],
  ["Blocos de 10 ms por intervalo. Os reordenados chegaram a tempo. Os reconstruídos substituem lacunas. Alguns pacotes atrasados podem corresponder a lacunas já contadas.", "10 ms blocks per interval. Reordered blocks arrived in time. Reconstructed blocks fill gaps. Some late packets may correspond to gaps already counted.", "Bloques de 10 ms por intervalo. Los reordenados llegaron a tiempo. Los reconstruidos rellenan huecos. Algunos paquetes tardíos pueden corresponder a huecos ya contados.", "Blocs de 10 ms par intervalle. Les blocs réordonnés sont arrivés à temps. Les blocs reconstruits comblent les manques. Certains paquets tardifs peuvent correspondre à des manques déjà comptés.", "每个时段内的 10 毫秒语音块。重排的块均及时到达，重建的块用于填补缺失。部分迟到包可能对应已计入的缺失块。", "区間ごとの 10 ms 単位のブロックです。並べ替えたブロックは時間内に届き、復元ブロックは欠落を補います。遅延パケットの一部は集計済みの欠落に対応する場合があります。"],
  ["{} em voz", "{} in voice", "{} en voz", "{} en vocal", "{} 人在语音中", "通話中 {} 人"],
  ["Transmissão", "Streaming", "Transmitiendo", "Diffusion", "正在直播", "配信中"],
  ["Assistindo", "Watching", "Viendo", "En visionnage", "正在观看", "視聴中"],
  ["Repasse sem assistir", "Forwarding without watching", "Reenvío sin ver", "Transfert sans visionnage", "仅转发，不观看", "視聴せず転送"],
  ["{} espectadores", "{} viewers", "{} espectadores", "{} spectateurs", "{} 位观众", "視聴者 {} 人"],
  ["{} voluntários", "{} volunteers", "{} voluntarios", "{} volontaires", "{} 位志愿者", "協力者 {} 人"],
  ["Falha marcada", "Flagged issue", "Fallo marcado", "Problème signalé", "已标记的问题", "記録した問題"],
  ["Sem leituras neste indicador", "No readings for this metric", "Sin lecturas para este indicador", "Aucune mesure pour cet indicateur", "此指标没有读数", "この指標の測定値なし"],
  ["Isolado", "Isolated", "Aislado", "Isolé", "隔离", "隔離"],
  ["Híbrido", "Hybrid", "Híbrido", "Hybride", "混合", "ハイブリッド"],
  ["Comunitário", "Community", "Comunitario", "Communautaire", "社区", "コミュニティ"],
  ["Conexão", "Connection", "Conexión", "Connexion", "连接", "接続"],
  ["Limite de 300 mil amostras ou 1.000 sessões. Divida a análise em grupos.", "Limit of 300,000 samples or 1,000 sessions. Split the analysis into groups.", "Límite de 300.000 muestras o 1.000 sesiones. Divide el análisis en grupos.", "Limite de 300 000 échantillons ou de 1 000 sessions. Divisez l’analyse en groupes.", "最多支持 300,000 个样本或 1,000 次会话。请分组分析。", "上限は 300,000 サンプルまたは 1,000 セッションです。グループに分けて分析してください。"],
  ["blocos", "blocks", "bloques", "blocs", "块", "ブロック"],
  ["trocas", "changes", "cambios", "changements", "次切换", "回の変更"],
  ["links", "links", "enlaces", "liaisons", "条连接", "リンク"],
  ["p.p.", "pp", "p. p.", "pts", "个百分点", "ポイント"],
  ["Este guia roda neste PC. Para reabrir, procure Guia do Manga no menu Iniciar.", "This guide runs on this PC. To reopen it, look for Manga Guide in the Start menu.", "Esta guía se ejecuta en este equipo. Para volver a abrirla, busca la Guía de Manga en el menú Inicio.", "Ce guide s’exécute sur cet ordinateur. Pour le rouvrir, cherchez le guide Manga dans le menu Démarrer.", "此指南在本机上运行。要重新打开，请在开始菜单中查找 Manga 指南。", "このガイドはこの PC で実行されます。再度開くには、スタートメニューで Manga ガイドを探してください。"],
  ["Guia local", "Local guide", "Guía local", "Guide local", "本地指南", "ローカルガイド"],
  ["Pular para o conteúdo", "Skip to content", "Saltar al contenido", "Aller au contenu", "跳至内容", "本文に移動"],
  ["Primeiro servidor", "First server", "Primer servidor", "Premier serveur", "首个服务器", "最初のサーバー"],
  ["Métricas", "Metrics", "Métricas", "Mesures", "指标", "指標"],
  ["Arquivos", "Files", "Archivos", "Fichiers", "文件", "ファイル"],
  ["Encerrar guia local", "Close local guide", "Cerrar guía local", "Fermer le guide local", "关闭本地指南", "ローカルガイドを閉じる"],
  ["1 sessão", "1 session", "1 sesión", "1 session", "1 次会话", "1 セッション"],
  ["1 espectador", "1 viewer", "1 espectador", "1 spectateur", "1 位观众", "視聴者 1 人"],
  ["1 voluntário", "1 volunteer", "1 voluntario", "1 volontaire", "1 位志愿者", "協力者 1 人"],
  ["início fora da janela de retenção", "start outside the retention window", "inicio fuera del periodo de retención", "début hors de la période de conservation", "开始时间超出保留期限", "開始時刻が保存期間外"]
].map(row => [row[0], row]));
const tr = (key, value) => {
  const message = dictionary.get(key)?.[language] ?? key;
  return value == null ? message : message.replace("{}", value);
};
const staticText = Array.from(document.querySelectorAll(
  "[data-tr], .skip, .brand small, .bar nav a, footer p, footer button"
), el => [el, el.textContent]);
const aria = Array.from(document.querySelectorAll(".analysis [aria-label]"), el => [el, el.getAttribute("aria-label")]);
function applyLanguage() {
  const picker = $("report-lang");
  language = picker.selectedIndex;
  document.documentElement.lang = picker.value;
  format = new Intl.NumberFormat(picker.value, {maximumFractionDigits: 2});
  for (const [el, key] of staticText) el.textContent = tr(key);
  for (const [el, key] of aria) el.setAttribute("aria-label", tr(key));
  chartLanguage(tr, format);
  $("status").textContent = "";
  render();
}
const marks = summary => Object.values(summary.marks).reduce((total, count) => total + count, 0);
const n = x => x == null ? "—" : format.format(x);
const pct = x => x == null ? "—" : n(x * 100) + "%";
const ms = x => x == null ? "—" : n(x) + " ms";
function bytes(x) {
  const index = Math.max(0, Math.min(4, Math.floor(Math.log2(Math.max(1, x)) / 10)));
  return n(x / 1024 ** index) + " " + ["B", "KiB", "MiB", "GiB", "TiB"][index];
}
function element(tag, content, className = "") {
  const value = document.createElement(tag);
  value.textContent = content;
  value.className = className;
  return value;
}
function card(name, value, context) {
  const panel = element("article", "", "panel");
  panel.append(element("p", tr(name)), element("strong", value), element("small", tr(context)));
  return panel;
}
function list(items) {
  const table = element("dl", "", "panel");
  for (const [name, value] of items) {
    const row = element("div", "");
    row.append(element("dt", tr(name)), element("dd", value));
    table.append(row);
  }
  return table;
}
function describe(d) {
  const t = d.totals;
  const calls = d.count === 1 ? tr("1 sessão") : tr("{} sessões", n(d.count));
  $("range").textContent = calls + " · " + tr("{} de coleta", duration(d.elapsed))
    + (d.partial ? " · " + tr("início fora da janela de retenção") : "");
  $("summary").replaceChildren(
    card("Maior p95 de latência", ms(d.maxRtt), "Ida e volta no pior intervalo"),
    card("Perdas QUIC", pct(d.quicLoss), "Pacotes perdidos no transporte"),
    card("Em voz com o grupo", duration(d.voiceTime), "Estimativa somada por sessão"),
    card("Falhas marcadas", n(marks(d)), "Voz, vídeo e conexão")
  );
  $("details").replaceChildren(
    list([
      ["Pico de pessoas em voz", n(d.peakVoice)],
      ["Diretas por tempo de conexão", pct(d.directShare)],
      ["Mudanças para relay / para direta", n(t.path_to_relay) + " / " + n(t.path_to_direct)],
      ["Reconexões / mudanças de coordenação", n(t.reconnects) + " / " + n(t.handovers)],
      ["Maior tempo para detectar a saída", ms(d.maxHandover)],
      ["Maior variação da voz p95", ms(d.maxJitter)],
      ["Maior intervalo entre blocos de voz", ms(d.maxVoiceInterval)],
      ["Blocos de voz ausentes", n(t.voice_gap)],
      ["Voz reordenada / reconstruída", n(t.voice_reordered) + " / " + n(t.voice_concealed)],
      ["Blocos atrasados ou repetidos", n(t.voice_late)],
      ["Perdas informadas pelo QUIC", pct(d.quicLoss)],
      ["Marcas de voz / vídeo / conexão", [d.marks.voice,d.marks.video,d.marks.connection].join(" / ")],
    ]),
    list([
      ["Enviado / recebido", bytes(t.up_bytes) + " / " + bytes(t.down_bytes)],
      ["Vídeo enviado na origem", bytes(t.video_source_bytes)],
      ["Upload evitado", d.savedShare == null ? "—" : bytes(t.video_avoided_bytes) + " · " + pct(d.savedShare)],
      ["Vídeo repassado a outros", bytes(t.forwarded_bytes)],
      ["Quadros recebidos / decodificados", n(t.video_received) + " / " + n(t.video_displayed)],
      ["Maior trânsito do vídeo p95", ms(d.maxVideo)],
      ["Maior espera pela primeira imagem", ms(d.maxFirstFrame)],
      ["Maior intervalo entre imagens", ms(d.maxDecodeInterval)],
      ["Intervalos de vídeo acima de 500 ms", n(t.video_gaps)],
      ["Trocas após falha de repasse", n(t.video_fallbacks)],
      ["Descartes de fila", n(t.queue_dropped)],
      ["Pico de CPU / memória da janela",
        d.peakCpu == null ? "—" : n(d.peakCpu) + "% / " + n(d.peakMemory) + " MiB"],
    ])
  );
}
function table() {
  const header = element("thead", ""), body = element("tbody", "");
  const labels = ["Versão", "Política", "Sessões", "Em grupo", "Diretas", "Pior p95", "Lacunas de voz", "Upload evitado"];
  const titles = element("tr", "");
  for (const label of labels) titles.append(element("th", tr(label)));
  header.append(titles);
  for (const d of groups(selected)) {
    const values = [d.build, tr(modes[d.mode]), d.count, duration(d.voiceTime), pct(d.directShare),
      ms(d.maxRtt), pct(d.gap), d.savedShare == null ? "—" : bytes(d.totals.video_avoided_bytes)];
    const row = element("tr", "");
    for (const value of values) row.append(element("td", value));
    body.append(row);
  }
  $("comparison").replaceChildren(header,body);
}
function options(control, first, values, requested) {
  control.replaceChildren();
  if (first) control.add(new Option(first, ""));
  for (const [key,label] of values) control.add(new Option(label, key));
  if (values.some(([key]) => key === requested)) control.value = requested;
}
const runA = $("runA"), runB = $("runB");
function setTab(pair) {
  comparing = pair && selected.length >= 2;
  $("compare-tab").disabled = selected.length < 2;
  $("compare-tab").setAttribute("aria-pressed", comparing);
  $("timeline-tab").setAttribute("aria-pressed", !comparing);
  $("pairHint").hidden = selected.length >= 2;
  $("pair").hidden = !comparing;
  $("timeline").hidden = comparing;
}

function compare(changed) {
  if (runA.value === runB.value) {
    const other = changed === runB ? runA : runB;
    other.value = selected.find(r => r.id !== changed.value).id;
  }
  const a = database.get(runA.value), b = database.get(runB.value);
  const readings = [a,b].map((run, index) => {
    const data = summarize([run]);
    $(index === 0 ? "statsA" : "statsB").replaceChildren(list([
      ["Duração", duration(data.elapsed)],
      ["Maior p95 de latência", ms(data.maxRtt)],
      ["Perdas QUIC", pct(data.quicLoss)],
      ["Falhas marcadas", n(marks(data))]
    ]));
    return {...data, ...delivery(run), toRelay: data.totals.path_to_relay, toDirect: data.totals.path_to_direct};
  });
  const [x,y] = readings;
  const head = element("thead", ""), body = element("tbody", "");
  const titles = element("tr", "");
  for (const title of ["Indicador", "A", "B", "B − A"]) {
    const th = element("th", tr(title));
    th.scope = "col";
    titles.append(th);
  }
  head.append(titles);
  const signed = d => (d > 0 ? "+" : "") + n(d);
  const diff = (left,right,percent) => left == null || right == null ? "—"
    : percent ? signed((right-left)*100) + " " + tr("p.p.") : signed(right-left);
  const rows = [
    ["Formatos observados", "formats", values => values.join(", ") || "—", false],
    ["Segundos transmitindo com público", "sourceMs", v => n(v / 1000), "seconds"],
    ["Espectadores em média", "audience", n],
    ["Tempo com repasse planejado", "helped", pct, "percent"],
    ["Upload de vídeo na origem (Mbps)", "uploadMbps", n],
    ["Upload na origem por espectador (Mbps)", "perViewerMbps", n],
    ["Quadros produzidos por segundo", "sendFps", n],
    ["Segundos assistindo", "viewerMs", v => n(v / 1000), "seconds"],
    ["Quadros decodificados por segundo", "viewFps", n],
    ["Lacunas de voz", "gap", pct, "percent"],
    ["Maior p95 de ida e volta (ms)", "maxRtt", n],
    ["Maior p95 de trânsito do vídeo (ms)", "maxVideo", n],
    ["Rotas diretas", "directShare", pct, "percent"],
    ["Maior espera pela primeira imagem (ms)", "maxFirstFrame", n],
    ["Maior intervalo entre imagens (ms)", "maxDecodeInterval", n],
    ["Maior intervalo entre blocos de voz (ms)", "maxVoiceInterval", n],
    ["Mudanças de rota direta para relay", "toRelay", n],
    ["Mudanças de relay para rota direta", "toDirect", n],
  ];
  for (const [name,field,format,kind] of rows) {
    const row = element("tr", ""), label = element("th", tr(name));
    label.scope = "row";
    const delta = kind === false ? "—" : kind === "seconds"
      ? signed((y[field] - x[field])/1000) : diff(x[field], y[field], kind === "percent");
    row.append(label,element("td", format(x[field])),element("td", format(y[field])),element("td", delta));
    body.append(row);
  }
  $("pairTable").replaceChildren(head,body);
  const notes = [];
  if (x.formats.join() !== y.formats.join() || x.formats.length > 1)
    notes.push("Os formatos de vídeo variaram.");
  if (x.audience != null && y.audience != null && Math.abs(x.audience-y.audience) > 0.1)
    notes.push("As audiências diferem. Confira o upload por espectador.");
  if (x.partial || y.partial) notes.push("Uma sessão já ultrapassou o período de retenção.");
  if ([x,y].some(v => !v.sourceMs && !v.viewerMs))
    notes.push("Uma sessão não tem duas amostras seguidas de vídeo comparáveis.");
  $("pairNote").textContent = notes.map(note => tr(note)).join(" ");
}
function preparePair(indices) {
  const active = selected.length >= 2;
  setTab(comparing);
  if (!active) {
    runA.replaceChildren();
    runB.replaceChildren();
    $("pairTable").replaceChildren();
    $("statsA").replaceChildren();
    $("statsB").replaceChildren();
    $("pairNote").textContent = "";
    return;
  }
  const optionsByRun = selected.map(r => [r.id,
    sessionName(r, indices) + " · " + r.build + " · " + tr(modes[r.mode]) + " · " + duration(r.samples.at(-1).elapsed_ms)
  ]);
  options(runA, "", optionsByRun, runA.value);
  options(runB, "", optionsByRun, runB.value);
  compare(runA);
}
function showTimeline() {
  const run = database.get(which.value);
  timeline(run?.samples ?? []);
}
function sessionName(run, indices) {
  const name = tr("Sessão {}", indices.get(run.id));
  return run.id.startsWith("r") ? name + " · " + run.id.slice(-6) : name;
}
function render() {
  const all = [...database.values()];
  const oldId = which.value;
  const versions = [...new Set(all.map(s => s.build))];
  options(build, tr("Todas"), versions.map(k => [k,k]), build.value);
  const subset = all.filter(run => !build.value || run.build === build.value);
  const policies = [...new Set(subset.map(s => s.mode))];
  options(mode, tr("Todas"), policies.map(k => [k,tr(modes[k])]), mode.value);
  selected = subset.filter(run => !mode.value || run.mode === mode.value);
  $("start").hidden = all.length > 0;
  app.hidden = !all.length;
  $("analysis-title").textContent = tr(all.length ? "Qualidade das chamadas" : "Métricas das chamadas");
  document.title = $("analysis-title").textContent + " · " + product;
  if (!all.length) {
    preparePair();
    options(which, "", [], "");
    timeline([]);
    for (const name of ["summary","details","comparison","range","origin"]) $(name).replaceChildren();
    return;
  }
  $("origin").textContent = demo ? tr("Demonstração · dados fictícios") : tr("Arquivos locais") + " · "
    + (all.length === 1 ? tr("1 sessão") : tr("{} sessões", n(all.length)));
  $("more").textContent = tr(demo ? "Abrir meus dados" : "Adicionar arquivos");
  $("demoNote").hidden = !demo;
  const indices = new Map(all.map((r,i) => [r.id,i+1]));
  options(which, "", selected.map(r => [r.id,
    sessionName(r, indices) + " · " + tr(modes[r.mode]) + " · " + duration(r.samples.at(-1).elapsed_ms)
  ]), oldId);
  preparePair(indices);
  describe(summarize(selected));
  table();
  showTimeline();
}
function reset() {
  files.value = "";
  database.clear();
  demo = false;
  $("status").textContent = "";
  render();
}
async function open(items) {
  if (!items.length || busy) return;
  busy = true;
  $("status").textContent = tr("Lendo arquivos neste computador…");
  const buttons = document.querySelectorAll(".analysis button:enabled, .analysis select:enabled");
  buttons.forEach(button => { button.disabled = true; });
  try {
    const batch = Array.from(items);
    if (batch.length > 100 || batch.reduce((total,file) => total + file.size,0) > 256 * 1024 * 1024)
      throw new Error("Abra até 100 arquivos e 256 MiB de cada vez.");
    let next = demo ? new Map() : database;
    for (const file of batch) {
      if (!/\.(json|csv)$/i.test(file.name)) throw new Error("Escolha arquivos JSON ou CSV exportados pelo Manga.");
      const content = await file.text();
      let input;
      if (/\.csv$/i.test(file.name)) {
        input = parseCsv(content);
      } else {
        try {
          input = JSON.parse(content);
        } catch {
          throw new Error("Não foi possível ler o JSON. Exporte novamente no Manga.");
        }
      }
      next = merge(next, input);
    }
    if (demo) reset();
    database = next;
    demo = false;
    $("status").textContent = "";
    build.value = mode.value = "";
    render();
  } catch (error) {
    // Only known messages may reach the page. No paths or parsed text.
    $("status").textContent = tr(dictionary.has(error.message) ? error.message
      : "Use um arquivo JSON ou CSV completo, exportado pelo Manga.");
  } finally {
    files.value = "";
    buttons.forEach(button => { button.disabled = false; });
    setTab(comparing);
    busy = false;
  }
}
function exportSummary() {
  const rows = ["build,policy,sessions,elapsed_ms,voice_group_ms_est,direct_share,rtt_window_max_p95_ms,voice_gap_ratio,video_source_bytes,video_avoided_bytes_est,forwarded_bytes,handovers,reconnects,marked_voice,marked_video,marked_connection,voice_reordered,voice_concealed,voice_late,first_frame_max_ms,decode_interval_max_ms,voice_interval_max_ms,path_to_relay,path_to_direct"];
  for (const d of groups(selected)) {
    const t = d.totals;
    rows.push([d.build,d.mode,d.count,d.elapsed,d.voiceTime,d.directShare,d.maxRtt,d.gap,
      t.video_source_bytes,t.video_avoided_bytes,t.forwarded_bytes,t.handovers,t.reconnects,
      d.marks.voice,d.marks.video,d.marks.connection,t.voice_reordered,t.voice_concealed,t.voice_late,d.maxFirstFrame,d.maxDecodeInterval,
      d.maxVoiceInterval,t.path_to_relay,t.path_to_direct].join(","));
  }
  const url = URL.createObjectURL(new Blob([rows.join("\r\n") + "\r\n"], {type:"text/csv;charset=utf-8"}));
  const a = document.createElement("a");
  a.download = demo ? "exemplo-ficticio.csv" : "manga-comparacao.csv";
  a.href = url;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
files.onchange = () => open(files.files);
document.querySelectorAll(".import").forEach(button => { button.onclick = () => files.click(); });
$("demo").onclick = () => {
  reset();
  database = merge(database, example());
  demo = true;
  render();
};
$("csv").onclick = exportSummary;
$("reset").onclick = reset;
$("compare-tab").onclick = () => setTab(true);
$("timeline-tab").onclick = () => setTab(false);
$("report-lang").onchange = applyLanguage;
runA.onchange = () => compare(runA);
runB.onchange = () => compare(runB);
$("swapRuns").onclick = () => {
  [runA.value, runB.value] = [runB.value, runA.value];
  compare(runA);
};
which.onchange = showTimeline;
mode.onchange = build.onchange = render;
window.addEventListener("dragover", e => e.preventDefault());
window.addEventListener("drop", e => e.preventDefault());
drop.addEventListener("dragover", () => drop.classList.add("over"));
drop.addEventListener("dragleave", () => drop.classList.remove("over"));
drop.addEventListener("drop", e => { drop.classList.remove("over"); open(e.dataTransfer.files); });
applyLanguage();
