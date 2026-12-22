# Manga for Windows

**Manga** is the Windows 11 x64 reference client for dTalk Draft 2. It supports channels, voice, text chat, invitations and simultaneous screen sharing. Manga is Portuguese for mango, the fruit on the application icon. This walkthrough explains the controls in English.

![Manga home and the top row of saved servers](screens/home.png)

## Upgrading from Moxim or Fluxo

Manga has replaced Moxim since version 1.10.0. Use **Início → Atualizações** in an installed Manga or Moxim client. For manual installation, quit the previous application and close its guide first. Starting with 1.12.0, right-click the tray icon and choose **Sair do Manga** (Quit Manga). The installer recognizes a registered per-user Moxim or Fluxo installation, replaces its program files in place and updates the Start menu entries to **Manga** and **Guia do Manga**. A separate portable copy stays untouched.

Windows installations from 1.20.0 onward recognize the current update key. For older versions or a [blocked update check](#updates), quit the app and guide and use the [official Windows installer](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.3.0) under the original Windows account. Existing device memberships and retained history migrate. Replace invitation and reconnection codes from 1.x. All 2.x participants use Draft 2.

On first launch select a language, choose an avatar and review voice, privacy and appearance. Existing users keep their profile and can replay the steps from **F1**. **Settings → Language** applies immediately. The Portuguese labels used in the detailed examples correspond to the same controls in other languages.

## Privacy and recovery

Use the shield in the title bar to inspect devices and route settings. Compare all eight groups of a verification code with the other person using a trusted channel. If the presented identity changes, you can leave it paused. Blocking a key locally protects this PC. Only the owner can revoke membership for everyone. Direct connections may disclose your IP. With **Relay only**, the client waits for relay service without switching to a direct path.

For a new PC, disconnect saved servers and open **Privacy** to create a password-protected recovery file. Use a unique passphrase and store it separately. On a fresh profile, import any private relay configuration first, then restore the file. Confirm your rooms before retiring the old machine. Use the recovered identity on a single computer. For an independent second device, ask for a separate invitation. A recovery file cannot reverse a revocation. See [local protection](local-privacy.md) and [network privacy](network-privacy.md).

## Run two devices

1. Open the application and select **Criar servidor** (Create server) or the **+** icon. Pick a name and select **Criar e abrir** (Create and open).
2. For a private routed IPv4 network, select **Opções avançadas → Isolado** before creation. For Internet connectivity, review the [transport choices](protocol/transports.md). Hybrid is the default.
3. Use **Convidar** (Invite) to create a single-use code for the other device. Send it privately. Keep the owner connected for the first admission.
4. On the other device choose **Entrar com convite** (Join with invitation), paste the code, review the server and select **Entrar** (Join). A saved server can be opened from the top bar later.
5. Open the same voice channel on both devices. Manga enables your microphone by default when you join. Click **Microfone ligado** beside the participant count to mute before testing silently. Choose **Transmitir tela → Vídeo de teste → Iniciar teste** to send synthetic video without capturing your screen. Select **Assistir** on the second device.
6. As the server owner, inspect **Painel P2P → Conexão → Ver rotas** to check the paths between devices. With three devices, confirm the guests have a route to each other before the owner exits.

One voice call can be active at a time. Switching calls ends your outgoing stream and enables the microphone by default in the new call. Browsing a different server or returning to the current call preserves a manual mute. The local guide opens with **F1**. You can inspect audio devices using `Manga.exe --audio`.

**Microphone status.** The [call indicator](pt-BR/guide/microfone-ligado.png) shows **Microfone ligado** in green or **Microfone silenciado** in red. Click it or press **Ctrl + Shift + M** to toggle the mic. Click **Entrada em 0%** to adjust a silent input. With push-to-talk enabled, hold the displayed key. Deafening and a private microphone test block automatic capture. If Windows cannot open the device, the mic returns to mute. Check the input and Windows microphone permissions before retrying.

The channel panel and room chat slide in and out. Members share the left panel with channels. Settings pages and screen picker tabs share a 180 ms fade and slide. Enable **Reduce motion** in Appearance or turn off **Animation effects** in Windows accessibility settings for immediate transitions. **X** or **Alt + F4** hides the window in the notification area. Voice, broadcasts, connections and local recording continue. To restore the window, click the tray icon, choose **Abrir Manga** or launch the same shortcut again. To end the session, right-click the icon and select **Sair do Manga**, or hold **Shift** while clicking the title bar **X**. If Explorer cannot provide an icon, the close action minimizes the window instead.

## Change the server image

As owner, select the active server name in the top bar and click **Edit server**. Choose one of eight symbols or click **Choose photo from PC**. Adjust the crop and check the preview. Click **Save** to publish or **Cancel** to leave the current icon unchanged. Picking a symbol again replaces the photo. Members on 2.0.1 or later receive a signed 48 × 48 thumbnail. Older 2.0.0 clients continue to display the fallback symbol.

![Choosing a server photo in Manga](screens/server-photo.png)

## Choose a screen

In a voice channel, open **Transmitir tela**. Search **Janelas** by window title or application name. Live thumbnails use the Windows desktop compositor. **Telas** shows small, periodically refreshed views of connected monitors. Thumbnails use a centered crop to fill their rounded cards. The stream retains the full frame. The gallery updates while open and releases previews on close. Restore minimized windows before selecting them. Windows may withhold previews for protected content. Confirm the selected source and audio in the footer before clicking **Transmitir**.

- **Som do app** starts on for new window shares and includes audio from the chosen process and its children. It can include another window of the same app.
- **Som do PC** starts on for new monitor shares. It excludes Manga's process tree. People can see notifications and other windows on the display. When adjusting a running monitor share, **Ver prévias** reveals the gallery to anyone viewing that display.
- The two switches keep separate choices while the picker is open. Adjusting a live stream keeps its audio choice. The test pattern sends video only. Microphone control remains separate.
- Choose resolution, frame rate and **Uso de internet**. **Automático** starts at the balanced target and steps down with persistent pressure on the outgoing queues. Choose **Economizar dados**, **Equilibrado** or **Mais detalhes** to use a fixed target. Hover over a preset for the per-copy bitrate.

![Windows screen picker with the moving test pattern and quality controls](pt-BR/guide/qualidade.png)

Joining voice leaves all remote screens unselected. Each publisher keeps a participant card and gets a second card labeled **Ao vivo**. Click **Assistir** to receive that screen and its application audio. Click another screen to switch, or click the selected card again to stop watching. A stream ending leaves the viewer in voice. It never starts another stream for them.

The participant strip stays centered under the video as chat opens or closes. When the cards exceed the available width, use the strip arrows or the mouse wheel. When no input has focus, the arrow keys, Home and End move through cards. Enter activates a screen. You can publish while watching another person. **Sua tela** returns to the local preview. Stopping your own stream leaves other publishers online.

![Two live screens, a participant strip and a chat panel in a five-person call](pt-BR/guide/telas.png)

## Connection check

Open **Início → Testar conexão** or **Configurações → Rede e contribuição → Testar conexão**. At launch the desktop reads local Windows connectivity hints and bandwidth estimates on a worker. Local values can include LAN traffic. They do not predict Internet speeds. The separate Internet test estimates download, upload, latency, jitter, packet loss and congestion.

- Automatic Internet testing requires an unrestricted online route and saved, Internet-enabled memberships. Turn off **Testar a internet ao abrir o Manga** to opt out. A new profile with no servers can run a manual test. On a metered or unknown-cost route, only an explicit request can start an Internet measurement.
- Isolated, offline, relay-only and custom relay sessions prevent external diagnostics, even in a background tab. A mixed set of saved servers prevents automatic Internet tests. Open only eligible servers to run a manual test. Unattended and QA clients skip Internet measurements.
- Calls, connection setup, sharing and update transfers take priority. A new connection cancels an active probe. The test button also cancels a running test. A short sample cannot establish a sustained upload capacity, and these estimates never alter forwarding permissions, quotas or media quality.
- The [Cloudflare speed test](https://github.com/cloudflare/speedtest) requests use HTTPS GET and POST with synthetic bodies at `speed.cloudflare.com`. The app also sends ICMP echo requests to `1.1.1.1`. The provider sees your public network address. A run uses up to 4 MiB of test payload plus protocol overhead. No room identifiers, conversation data, screen content or audio are part of the test.
- The app compares round-trip times before and during transfers. Filtered ICMP falls back to warm HTTPS timings. Missing readings appear as dashes. Only the automatic-test preference is stored. Results stay in memory for this session. The [optional per-server recording](#personal-network-settings) and update checks have their own settings.

## Personal network settings

The advanced **Painel P2P** is available only to the holder of the server's owner key. A display name or avatar change preserves the role. **Ctrl + Shift + P** opens this panel for owners and **Minha rede** for other participants. Anyone can open **Configurações → Rede e contribuição** from the gear. Choose **Métricas e conexão → Reconectar** to exchange a private reconnection code with another member. In an isolated server these controls appear directly under **Rede e contribuição**.

Open **Configurações → Rede e contribuição → Repasse de vídeo** from Home or a server that permits forwarding. **Upload total do PC** limits the combined copies of other people's video across every open membership. The default is **50%**. At 40 Mbps available, the PC can forward up to 20 Mbps. Choose **75%** for 30 Mbps, **Sem limite** for no personal speed ceiling, or **Usar 50%** to restore the default. The choice is saved on this PC. Your microphone, screen broadcast, chat and network headers stay outside this forwarding budget.

![Manga sharing a 20 Mbps limit across servers on a simulated 40 Mbps connection](pt-BR/guide/contribuicao.png)

- **Seguir o PC** is the default for new memberships. You can set an additional, lower Mbps limit for this server or set defaults for future memberships from Home. An existing numeric limit stays in place, even with **Sem limite**. Select **Seguir o PC** beside the Mbps field to remove it.
- **Cota por sessão** controls forwarded data per server for the current session. New desktop memberships start with **Sem limite** unless a different default was saved at Home. Existing finite quotas remain in force. Choose the suggested amount and adjust with **−** and **+**. Choose **Sem limite** beside the quota to lift it. The usage counter keeps running and the PC and server speed limits stay unchanged. A volunteer may stop accepting new copies shortly before reaching a finite quota. Raising or removing it can resume forwarding without reconnecting.
- **Enquanto assisto** is the initial desktop choice for hybrid and community servers. It forwards the selected screen only. Leaving the screen stops that contribution. **Nunca** blocks forwarding, and saved opt-outs are preserved. Only community servers allow **Mesmo sem assistir**. Isolated servers never use volunteers.
- Under **Métricas e conexão**, **Salvar métricas deste servidor** is off by default. Use **Métricas locais** to export or delete your own records. The app never sends them to the owner automatically.

The Windows client samples the active interface once per second, using [historical bandwidth estimates](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getipnetworkconnectionbandwidthestimates) and the [outgoing byte counter](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/ns-netioapi-mib_if_row2). It discounts competing traffic. A recent eligible [connection check](#connection-check) can lower the estimate for up to 15 minutes on the same network. Nominal adapter speed alone cannot establish internet capacity. With a percentage selected, forwarding waits for an estimate. This monitoring runs in the tray, works without recording and starts no external speed tests.

Planning admits whole copies at the quality's maximum rate, with up to three destinations per volunteer. The desktop also checks encrypted video bytes per copy over a rolling second. A lower limit takes effect on subsequent sends. The actual rate can be lower than the ceiling. Rising call latency, loss, late voice packets or full send queues can reduce or pause forwarding even in **Sem limite**. The publisher can serve viewers directly while the helper recovers in steps without rejoining.

## Channels and members

**Membros** counts all authorized members in the server, including offline devices. A member remains visible after disconnecting and returns to the same row identity when reconnecting. Members with single-channel invitations see only people whose access overlaps theirs. For a complete initial list, use 1.15.0 or later on the owner’s PC. With an older or unreachable owner, the client can show previously learned members.

The list displays **Online**, **Ausente** (away) or **Offline**. Five minutes without Windows input changes the status to away. Using any application clears it on the next one-second check, even with Manga in the tray. The client transmits only the state change. Older peers appear online while connected. Speaker controls remain in the voice channel.

Use the **Canais** and **Membros** tabs on the left. Focus a tab and press the left or right arrow key to switch. The member tab has a name search and unread indicators. The right sidebar displays only room chat.

## Text chats

The [temporary 2.4.0 preview](pt-BR/avaliacao-chat.md) starts with two simulated contacts. In that build, open **Demonstração local → Reabrir offline** to check persistence or local erasure while both guests are offline. Close with X to discard the profile. The regular portable client uses your normal profile.

Click a connected member to start a private chat. Open a previous chat even when the other person is offline. The channel and active voice connection remain available. Right-click a member to view their profile and adjust local volume. **Ctrl + K** opens an unread or recent private chat in this server. **Esc** returns to the channel after closing any active editor, topic or filter. Use the button next to member search to create a private group of 3–10 people. Its membership is fixed. In a direct chat, wait for the contact to connect. In groups using Manga 2.4, send even when everyone else is offline. The sender sees pending delivery or a partial count until all the other devices confirm receipt. Any recipient can forward the original message and its delivery receipts to another group member. Each new recipient must connect to someone holding a copy.

Click the contact’s name in a private chat to open the people, files and links panel. **Reply** opens a side thread. The reply count on the original post reopens it. Narrow views keep replies in the chat column. Both editors retain their own draft. The **+** and emoji menus appear above the active editor. Press **Esc** or click outside to close them.

![A silent private reply in Orbit Club while voice stays connected](pt-BR/guide/conversa.png)

Turn on **Avisos discretos no computador** in the chat preferences for an unread dot on the window and tray icons. With Manga in the background, private messages and highlighted channel mentions or replies can trigger a generic system notification. Clicking it restores Manga. It never contains a participant, server, channel or message preview. Alerts are off by default. Muted conversations and `@silent` posts do not trigger pop-ups. Desktop settings control delivery and notification history.

In a voice channel, open the chat bubble on the channel row to read and write without joining the call. Expand the sidebar for more space. Channels and private conversations share the same controls.

- Press **Enter** to send and **Shift + Enter** for another line. Open **Ajustes do chat** for compact rows, font size, spacing, typing visibility or sending with Ctrl + Enter. Press Up in an empty composer to edit your last eligible message.
- Use **Aa** to format a selection. Paste a web URL over selected plain text to turn it into a link. Review the full destination before opening it. Try **@** for people, **#** for channels, **:** for emoji or **/** for commands. Scroll or use arrows and Page Up or Page Down to browse all matches. Tab accepts the selection. Try `/details`, `/drafts`, `/server` and `/reminders`. **Ctrl + E** opens 1,383 text emoji in eight categories. Search by localized name, English shortcode or emoji. The hand changes the skin tone of supported emoji for the current session. Hold Shift to insert several. Rendering depends on system fonts. Reactions use a separate set of 96 icons. **Ctrl + G** opens your GIF collection. **Ctrl + Shift + G** opens stickers. **Ctrl + S** lets you save text drafts and reply references on this device, separately for each conversation and topic. The default is session-only.
- Hover over a message or right-click it to reply, quote, react, start a topic, forward, bookmark, pin, set a reminder or mark unread. Check the destination before forwarding private content. Personal pins and reminders belong to this profile. Press Ctrl+Shift+R to view reminders, snooze for one hour or dismiss a reminder while keeping the bookmark. Overdue reminders stay pending when reopening the server, including after marking all chats as read. The owner can pin for the entire channel. Use **+** for polls, timestamps, voice notes and files.
- Press **Ctrl + Shift + L** to see server members or private participants, review shared files and links, and jump to their messages. Opening the panel never downloads files or visits websites. Inside a thread, the file and link lists cover its first message and replies.
- Use **Ctrl + F** to search one conversation. Try `from:me has:image` or `has:poll -has:link`. Search skips spoiler text and concealed file names. Use `has:spoiler` to find those messages. **Ctrl + Shift + F** searches available channels and can include local private history if you explicitly select it. **Ctrl + Shift + I** shows unread messages. **Ctrl + Shift + K** finds channels and people. Use **Alt + ←** and **Alt + →** or the title bar arrows to go back and forward between channels, topics and private conversations on this server. A mouse side button reserved for push-to-talk stays reserved. **F6** or **F8** moves focus to messages. Use F8 when F6 is your push-to-talk key. **Ctrl + /** lists the shortcuts.

For private files or folders, use [Send files](#file-hub). A batch of inline channel attachments holds up to four files, 10 MiB each. Paste an image or drop files in a channel. Drag the thumbnails or use the arrow controls to reorder the queue. Open an image to check it before sending. Use the pencil to change the name shown in chat. Renaming keeps the original extension and leaves the file and its metadata untouched. The caption travels with the first file. Each file is a separate message. Recipients request the file while the author is online and has it available. Spoilers only conceal the display. Recipients can still save or forward files and read embedded metadata. A click on the disk control of a downloaded private attachment keeps it in this profile. The limit is 128 files or 128 MiB per server and local identity, whichever comes first. **Salvar em uma pasta** saves a separate external file. Audio and video previews cover up to a minute. No file is opened in an external player automatically.

The latest 1,000 messages per private conversation are kept on participant devices. **Apagar só para mim** removes one local message. **Apagar histórico local** clears the local conversation including its drafts, bookmarks and retained attachments. **Privacidade → Histórico e arquivos → Apagar conversas privadas** clears all private conversations in this server on the current device. Other participants’ copies, exported files and the personal sticker collection remain independent. The recovery file excludes private history and stored drafts. Read the [privacy notes](local-privacy.md) before changing devices.

## Settings

The top bar shows your server icons or initials. Hover for the name, status and short ID. Right-click for server options. Click the active server for its menu. Click the Manga logo to return Home. When a call stays active in another server, use the call banner to return.

Open **Configurações** with the gear next to the headphones in a server, or the gear on the Home panel. The settings panel groups profile, microphone, voice processing, audio output, broadcast, notification, shortcut, update, storage, network, privacy, appearance and language controls. Press **Ctrl + F** and try `ruido`, `volume do jogo` or `60 fps`. Accents and case are optional. Use the arrow keys to move through results, **Enter** to select a section and **Esc** to clear the search or close the panel.

![The Manga settings panel showing a sample profile, search and thirteen sections](pt-BR/guide/configuracoes.png)

Settings save automatically. Finish editing your name with **Enter** or by leaving the field. The text below the sidebar tells you which settings you are changing.

- At **Início**, set the default profile for new servers and the audio and video defaults for servers that follow them. An active call follows changes to the defaults it uses.
- Inside a server, edit the profile other members see and choose local devices, volumes and stream settings for that server. **Usar padrão do Manga** resets the open media section to the application defaults. **Padrão do Windows** follows the system device.
- **Atalhos**, **Atualizações** and **Armazenamento e dados** apply across servers on this computer.

Switching microphone or output can briefly pause sound while Windows opens the device. The call stays connected and changing the input preserves mute. In **Transmissão**, changing the resolution, frame rate, encoder or cursor can briefly interrupt video while the encoder restarts. The source and voice session stay the same.

## Voice channel backgrounds

The submitter can withdraw a pending photo before approval and submit it again later. Once the owner approves a proposal, the owner manages its visibility.

In a voice channel, select the picture icon next to **Convidar**. Open **Servidor → Enviar foto** to propose a PNG, JPEG or WebP image up to 16 MiB, 25 megapixels and 8,192 pixels per side. **Em análise** shows a submission to its author and the owner until approval. Approval adds the image to the server gallery. A cached copy can be supplied by an authorized member when the original uploader is offline.

![The owner chooses two approved pictures, a five-second interval and Aplicar a todos](pt-BR/guide/fundo-canal.png)

The owner chooses **Imagem** for a still or **Slides** for 2–12 pictures. Select them in display order. Choose 5, 10 or 30 seconds, 1 minute or 5 minutes. Adjust **Escurecer** and click **Aplicar a todos**. This setting applies to all voice channels of the server. The owner can remove approved pictures or switch to a fixed background.

**Usar fundos locais** returns control to each member. Under **Só neste PC**, choose a built-in landscape or import personal pictures with **Do computador**. Local backgrounds stay private and retain the per-channel preferences from earlier versions.

## File hub

In Manga 2.4, choose **File hub** in the sidebar. Check the server, search by title, description, file name, tag or member, and filter by category, availability or favorites. Open the source counts to see complete seeds and peers. Peers can contribute complementary verified pieces even when no one has a complete copy.

1. Choose **New publication** or drop a folder on the catalog. Add files or folders and check the relative paths. Hidden files, shortcuts and links are skipped. A package contains up to 4,096 files and its index can occupy up to 1 MiB. Write a title and optionally add a description, category and tags. Review the audience and publish. Keep the files in place and the server open. You can edit the details later. A change to the files requires a new publication.
2. For private sharing, open the intended direct chat or private group. Choose **+ → Send files** or drop files and folders there. Confirm the conversation before sending. For a one-to-one chat the contact needs to be online with Manga 2.4 or later. In a private group running 2.4, the card can wait for each recipient. Downloading a file still requires a participant with the requested data. Only these participants can see the card and exchange the files. Reopen **+ → Private files** to find transfers after clearing chat history.
3. Open a publication or card and select **Choose files**. Check the files or folders you want. Review their total size, availability, destination and free space. Manga preserves subfolders and uses distinct names to avoid overwriting existing files. Neither server nor private transfers impose a file size cap. Allow space for verification data on the profile drive as well.
4. In **Transfers**, prioritize a file or adjust the selection. Unchecking an unfinished file discards its partial download when confirmed. Pause keeps the progress and stops sending pieces. Waiting items resume when a source returns. Switching views leaves transfers and calls running.
5. A download can supply verified pieces and **automatically becomes a seed** on completion. In **My uploads**, use **Stop sharing** on just one file or the entire package. The regular client remembers this choice after restarting. Keeping a copy available requires Manga, the server and the file to remain accessible.

Only the publisher can withdraw a listing. Deleting a private file message for everyone withdraws its listing. Clearing your own message history leaves transfers active. Saved copies stay on disk. Check the sender before opening a file. A server has 256 reusable public slots per publisher. The single-file option remains compatible with 2.3. See [how the hub exchanges files](protocol/hub.md).

## Soundboard

![English Soundboard opened from the sidebar](screens/soundboard.png)

Join a voice channel and select either the waveform in the call controls or the Soundboard shortcut beside **Share screen** at the bottom left. Both buttons open the same library. The panel follows the button when you resize, maximize or hide chat. Use **+** beside the tabs to create a category. The arrow opens the full list. The library belongs to this server. Every member can create categories and use **Adicionar**. Choose a WAV, MP3 or OGG (Vorbis or Opus) recording. Import accepts mono or stereo files up to 128 MiB at 8–192 kHz. The member limit is 128 sounds and 128 custom categories. Each library holds up to 512 sounds and 512 category announcements.

In **Manga 2.3.0**, drag either handle on the waveform or type the start and end times in minutes and seconds. Drag the selection to move it. For recordings longer than a minute the first 60 seconds are selected initially. Use the magnifier to zoom in or out and the reset arrow to restore the initial selection. Press play to hear a private preview. Choose a name, category and emoji or photo, then confirm **Add sound**. Only the selected audio (up to 60 seconds) goes into the server library. The original file stays unchanged.

![Trim and preview a selection before adding a sound](pt-BR/guide/adicionar-som.png)

![Soundboard with the panel at 71% and one paused effect at 200%](pt-BR/guide/soundboard.png)

Click the tile to play in the current voice channel immediately. Each click replaces your previous sound and starts at the beginning. Pause and resume your latest sound with the upper-left control. Other participants and private previews play independently. The shield menu lets the owner restrict **Reproduzir na chamada**.

Use the headphones at top right for a private preview. Click them again to pause or resume. Drag on the waveform to seek. Playing in the call closes the preview. To browse with a keyboard, press **Ctrl + F** to search by name or category, **↓** to enter the results, **Tab** to focus a control, then **Space** or **Enter**.

**Volume dos efeitos** controls this server's soundboard on your PC. Right-click a tile to adjust **Este som** or edit without playing. Both sliders run from 0% to 200%. Double-click to restore 100%. Right-click a participant and enable **Silenciar efeitos sonoros** to stop that person's effects locally and ignore future triggers, including other people's uploads. Voice and streams stay audible.

Each listener uses a verified local copy. A missing file skips that play. A cloud means you can click to download, then click again when ready. **Indisponível** means the client is waiting for a source. An authorized member can supply a verified copy to someone joining for the first time with the uploader offline. See [storage settings](#storage-and-privacy) for caching controls. Update everyone to 1.20.0 for this handoff and synchronized pause. The [soundboard protocol](protocol/sessions.md#optional-soundboard) also supports the more limited playback and sharing of 1.19.0 and direct downloads and private previews in 1.18.0.

Only the uploader can delete a sound. The owner can edit its name, category or icon and can use the shield to let other members edit these details. Editing another person's sound requires their client to be online to sign the change. Editing preserves the original uploader and the audio. A peer who has received a sound may have kept a separate copy.

## Profile photos

Choose **Meu perfil → Adicionar foto** and select a PNG or JPEG of up to 16 MiB, 25 megapixels and 8,192 pixels per side. Drag to frame the picture. Use the wheel or **Zoom**, rotate, mirror, adjust brightness and contrast, and check the circular preview. **Aplicar recorte** saves a 384-pixel PNG without source metadata. **Ajustar foto** reopens the saved crop. Cancel to keep your photo and sharing choice. The original stays untouched. Sound icons use the same editor with a square preview and a 64-pixel output. Use **Trocar foto** or the trash button to change or remove it. The eight standard avatars remain available during loading and when an image cannot be read.

A server follows the Home photo unless you override it in that server. The curved arrow restores the Home choice. **Compartilhar foto** is visible before choosing a file and starts on for a new profile. Images saved by 1.15.0 stay private until explicitly enabled. Changing the switch inside a server gives that server its own selection.

When sharing is on, authorized members with overlapping access can request a 128 × 128 PNG directly from the author. The [signed update](protocol/sessions.md#optional-direct-profile-photos) covers the server, device, version and SHA-256 digest. The client verifies it before displaying the image in the member list, calls and chats. Chat attachments use separate controls. Older clients see the standard avatar.

Starting with 1.17.0, another authorized member can [supply a verified copy](protocol/sessions.md#optional-profile-photo-cache-exchange) while the author is offline. The helper and recipient must both support cache exchange and hold valid, overlapping grants for the same server, including a verified grant for the author. Until an eligible source is available, a missing thumbnail falls back to the standard avatar.

Turning off **Compartilhar foto** or removing a shared photo sends a newer signed withdrawal. A member that was offline learns of the change from the author or an authorized member with the update. Earlier versions cannot replace that withdrawal. The author cannot recall copies someone has already saved.

## Notification sounds

Open **Configurações → Sons e avisos**. The eight switches start on. Use the play button to audition an enabled sound on the selected output. **Volume dos avisos** starts at 50% and ranges from 0% to 100% independently of call, voice and game levels. Set defaults at Home or override this section in a server.

![Notification volume and eight sound switches in Manga](pt-BR/guide/sons.png)

The two entry cues use the same recording. The joining participant and existing members can still configure their respective cues separately. Joining with the mic enabled plays only the entry cue. Only the remaining participants hear a departure. Microphone changes play locally for the person speaking. Starting and ending a broadcast alert the entire call. Deafening suppresses call alerts. A new private message can alert the recipient outside a call. Use **Mensagem recebida** to turn message sounds on or off. Channels start with sound off. In the channel menu, use **Ativar som deste canal** to hear alerts for incoming unread messages. Muted conversations and topics stay quiet. Start with `@silent ` or right-click Send to suppress the sound on compatible versions. History, edits and reactions do not trigger sounds.

The Windows client decodes the eight embedded stereo MP3s once at 48 kHz. The local mixer adds them to the selected WASAPI output and its acoustic echo reference. The clips never enter the voice or game packet encoder. The client tracks confirmed channel membership and the broadcaster across repeated snapshots and quality changes. Explicit exits are immediate. A missing peer has six seconds to reconnect before a departure is announced.

## Quick audio controls

Right-click the microphone or headphones in the lower-left profile bar. You can also focus either button and press **Shift + F10**. The central call controls keep the arrows beside both icons. A left-click toggles the microphone or deafens the call. With push-to-talk enabled, the microphone button pauses or resumes the key.

**Microphone.** Choose **Dispositivo de entrada**, change **Perfil de entrada** or adjust **Volume de entrada**. **Nível de entrada** shows the outgoing microphone signal after voice processing and manual gain. The meter stays idle while muted. Opening the menu does not start a recording.

![Microphone menu with a device, input profile, volume slider and live level meter](pt-BR/guide/microfone.png)

**Headphones.** Choose **Dispositivo de saída** and adjust **Volume de saída**. This changes local playback while preserving the relative voice, game and participant levels. It leaves your outgoing microphone and shared game audio unchanged.

![Headphone menu with the output selector and volume slider](pt-BR/guide/fone.png)

Each level starts at **100%**, including on upgrade. Drag from **0% to 200%**, or click the slider and use the left and right arrows for one-point steps. Double-click the slider to reset it to 100%. At 0% the corresponding signal is silent, but the device stays active. Use the microphone button to stop capture. Start low and raise the level gradually to avoid distortion.

Select **Configurações de voz** to open the matching settings section. From **Início**, set the defaults. In a server, **Usar padrão do Manga** restores the current section.

## Voice profiles

Under **Configurações → Perfil de voz**, choose the processing for your microphone. Changes take effect during the call.

- **Voz focada** (Focused voice) is the default. It combines echo cancellation, noise isolation and automatic digital gain.
- **Entrada direta** (Direct input) bypasses all three effects. Upgrades map a previous explicit choice to disable isolation to this profile, including per-server overrides.
- **Personalizado** (Custom) remembers individual switches. Changing a switch selects this profile. Selecting a preset keeps the last custom combination.

![Individual controls for noise isolation, echo cancellation and gain](pt-BR/guide/voz.png)

Each session uses [Sonora](../NOTICE.md) AEC3 with a short, bounded mono reference from the local Manga output mix, after volume adjustments. Switching the output resets the reference. Other applications are outside the reference. AGC2 runs after noise isolation, with a digital gain ceiling of 18 dB and a peak limiter. Windows device gain stays unchanged. These settings apply to the outgoing microphone only.

## Push-to-talk

**Configurações → Atalhos → Apertar para falar** starts off. Choose F2, F3, F5, F6 (default), F7, F12, Mouse 4 or Mouse 5. Hold the selected key or button to speak and release it to mute. Choose a binding that does not conflict with your game. It works independently of the optional game shortcuts. The microphone button and **Ctrl + Shift + M** pause or resume the binding. Changing the binding or disabling the feature closes the microphone. Release the key before speaking again after a room change, input switch, private test or deafen.

During an active call, the media worker checks just the selected button independently of the window refresh rate. The button remains available to the foreground application. When the microphone closes, queued frames from the previous capture are discarded.

## Microphone noise isolation

Use the sliders button next to hang up and toggle **Isolamento de ruídos** in **Áudio da chamada**. To set the default for other servers, use **Início → Configurações → Microfone**. Choose **Usar padrão do Manga** in the server's **Microfone** panel to restore the input device, input level and voice profile. Use that command under **Perfil de voz** to reset processing alone.

Mute the microphone and keep sound on. Right-click the microphone, select **Configurações de voz → Testar** and talk for up to eight seconds. Watch the input meter. Click **Concluir** to finish early, then **Ouvir** to listen. Toggle isolation as the same recording plays. The last choice takes effect immediately. The sample stays in memory on the local computer. **Descartar**, switching inputs or leaving the section clears it. Neither recording nor playback feeds the room.

The Windows client processes 480 mono samples at 48 kHz before Opus encoding. The noise stage keeps its input and bypass paths aligned by delaying them one 10 ms frame. RNNoise starts immediately while a background thread checks and prepares the bundled low-latency DeepFilterNet3 model. If the model is unavailable or too slow, RNNoise continues. The two paths fade between aligned samples. With isolation enabled, an adaptive high-pass filter measures low-frequency energy and raises its cutoff during gusts before either model processes speech. There is no extra capture frame. Game audio and Opus framing are unchanged. The filter can reduce fan, wind, keyboard and mouse noise. It does not identify the intended speaker. TV dialogue and other voices may still be audible. Use headphones to avoid echo.

### Wind from one participant

Right-click the connected person under **Membros** and enable **Reduzir vento**. The client applies an adaptive high-pass filter and RNNoise after decoding only that person's microphone. The extra processing adds one 10 ms frame to their local playback. Other voices, game audio and what other participants hear are unaffected. This switch defaults to off and resets when the participant disconnects. It works even if the sender uses an older client. If their microphone clips in a gust, a windscreen or moving the microphone out of the airflow can help.

## Build from source

The workspace uses Rust 2024. Install a current stable Rust toolchain with rustfmt and Clippy. The desktop needs FFmpeg for screen capture and playback. The protocol demo runs independently of FFmpeg.

### Windows

Open a Visual Studio developer PowerShell with the Windows SDK and C++ tools installed. Run these commands at the root of the checkout.

```powershell
rustup target add x86_64-pc-windows-msvc
./scripts/build.ps1
```

The expected binary is `target/x86_64-pc-windows-msvc/release/moxim.exe`. The GNU toolchain is the cross-build path tested for the initial public source tree. The MSVC path requires independent verification. For a local debug build on Windows, use `cargo build --locked`. Distributions use `Manga.exe` and `GuiaManga.exe`.

### Linux or WSL

Install a host C toolchain, MinGW-w64 x86-64 GCC and windres. Then run the following.

```sh
rustup target add x86_64-pc-windows-gnu
bash scripts/build.sh
```

Copy `target/x86_64-pc-windows-gnu/release/moxim.exe` to a Windows directory as `Manga.exe`. Place a compatible `ffmpeg.exe` alongside it. Manga 2.3.0 uses FFmpeg 8.1.4 with `gfxcapture`, H.264, libx264, AMF, NVENC, QSV and the decoders for attachment previews. The matching `FFmpeg-8.1.4-source.zip` contains the build script and dependency sources. See [the cross-build recipe](../scripts/ffmpeg_windows.sh). Only use binaries from sources you trust.

### Voice model

The development executable can run with the built-in RNNoise model alone. For the same filter as the installer, provide the path to the development executable after building it. This example uses the Windows GNU target.

```sh
python3 scripts/voice_model.py --beside target/x86_64-pc-windows-gnu/debug/moxim.exe
```

The helper downloads a [pinned archive](../NOTICE.md) on the first run. To work offline, supply a copy with `--archive /path/to/sew-dfn3-0.11.11.tar.gz`. It verifies the archive and the model using SHA-256, caches the archive under `target/voice` and places `dfn3_ll.nnef.tar` next to the executable. Keep this file intact when moving the client. Manga never downloads models at runtime.

## Test

Run `cargo test --workspace --locked` for the default suite. On Windows, run the desktop checks in a test session with an interactive desktop. The profile test creates a disposable local profile. The navigation and call scripts need debug builds. Keep the test binary separate from your regular installation.

```powershell
python scripts/test_desktop.py --lang en
./scripts/test-p2p-profile.ps1 -Executavel ./Manga/Manga.exe
./scripts/test-tray.ps1 -Executable ./target/debug/moxim.exe -WithCall
./scripts/test-gallery.ps1 -Executable ./target/debug/moxim.exe
./scripts/test-navigation.ps1 -Executavel ./target/debug/moxim.exe
./scripts/test-p2p.ps1 -Executavel ./target/debug/moxim.exe
```

Place `ffmpeg.exe` next to the debug executable. The navigation test uses synthetic microphone samples, test video and a disposable profile. It checks the active microphone on entry, the clickable status, mute across navigation, a fresh join and the two independent photo preferences. It checks search and quick audio controls at 930 × 610, independent 0%, 100% and 200% levels, live media edits and persistence after reopening. It also checks a five-person call with two concurrent broadcasts, viewing while publishing, keyboard and mouse navigation, and moving the protected room directory. The two opt-in `media::session::adaptive_test` checks also need FFmpeg beside the Windows library test executable. The opt-in library tests under `media::audio::` exercise the packaged model, live fallback, isolated Opus calls, silent output and process loopback. Place the model next to the Windows library test executable and run it with `--ignored media::audio:: --test-threads=1`. No physical microphone is opened by these tests.

The same navigation run adds a category, loads a one-minute clip, exercises the crop editor for both kinds of photo, and verifies pause, resume, seeking, switching and deletion in a three-person session. It checks the popup against the measured button rectangle with and without chat, the two sound levels, per-actor suppression, sharing with the uploader offline and recovery of an unavailable sound. It also sets an ordered slideshow in one voice channel and an imported still in another, reopens the profile without the original file and resets one channel. To reproduce the audio boundary checks, run `cargo test --locked -p moxim --bin moxim --no-run`. Pass the printed test executable to `./scripts/test-sound-import.ps1 -Tests <path> -FFmpeg <path>`. Use a developer FFmpeg with lavfi, libmp3lame, libvorbis and libopus. The distributed video encoder is not needed for sound import.

The Windows library suite checks decoded speech after an explicit join, manual mute, channel switches, input failure and push-to-talk with synthetic input. Run `--ignored a_private_microphone_test_cannot_open --test-threads=1` separately to exercise the process-wide microphone test lock. For a separate foreground game check on a disposable desktop, run the library test executable with `--ignored --nocapture media::session::talk_test::game_in_foreground`. Focus the game and follow the press and release prompts for F6. Run the speech gain test on a Windows system with the offline speech synthesizer installed. For a listening check, compare the three profiles on each available microphone, first with headphones and then with speakers. Ask the remote participant to alternate speaking and listening while you change your distance from the microphone.

To exercise a migration, pass `-VersaoAnterior` with a path to a previous build to the profile test. Additional opt-in tests can contact public infrastructure or exercise local audio devices. Read their requirements before running them.

Run `python scripts/test_desktop.py --suite chat --lang pt-BR` from a Windows checkout with a debug client and the matching FFmpeg. Use a disposable desktop. The test creates temporary profiles and loopback peers. It exercises conversation switching, search, private retention, erasure, media and input. The isolated [interactive preview](pt-BR/avaliacao-chat.md) starts fresh each time.

## Package a Windows build

The packaging path below uses a clean Git checkout, Python 3.11+, NSIS 3, Rust with its documentation component, MinGW-w64 and an FFmpeg build with its matching `README.txt` and `LICENSE` alongside the `bin` directory. Install the Python dependency in a virtual environment. Run the Windows build first, then use the same checkout.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install "markdown-it-py>=3,<4"
python scripts/voice_model.py
bash scripts/build_guide.sh
python scripts/package_client.py /path/to/ffmpeg/bin/ffmpeg.exe
python scripts/installer.py --test
```

The test installer uses separate registry entries and a test directory. Validate it on a disposable Windows account with `scripts/test-installer.ps1` before building a distribution installer. Running `python scripts/installer.py` locally creates the regular installer, portable library kit, source archive and checksums in `dist/`. The portable client archive is an input. To build just the library kit, first populate the Cargo cache and run `python scripts/sdk.py`.

Review [third-party notices](../NOTICE.md) before distributing any binaries. The source repository and the [distribution repository](https://github.com/adrianosilveira13/dTalk-releases) have separate purposes. Publishing a source commit does not publish an installer.

## Updates

Open **Configurações → Atualizações** (Settings → Updates) to see whether the current installation supports signed updates. New installations with a configured key check GitHub automatically on startup. Turn off **Atualizações automáticas** to switch to manual checks. Upgrades preserve your previous choice. The portable build skips these checks.

If **Verificar e baixar** fails before the progress bar appears, see [Windows verification fails before the download](updates.md#windows-verification-fails-before-the-download). The 1.20.0, 2.0.0 and 2.0.1 clients can reject a local record created by 1.19.0 or earlier, even after a manual upgrade.

After downloading, choose **Atualizar ao sair** to keep talking until you choose **Sair do Manga**. Hiding the window in the tray leaves the update pending. Starting with the 1.6.0 client, **Reiniciar e atualizar** ends the current call and broadcast, installs the update and reopens Manga. Close the guide first. When upgrading from 1.5.0, the older client still requires leaving the call for an immediate restart.

Read [desktop updates](updates.md) for the update settings, offline tests, signing instructions and release procedure. Test builds use their own installation directory and a temporary key. A fork should choose its own application identifier and channel before distribution.

## Storage and privacy

Manga creates new profiles in `%LOCALAPPDATA%\Manga`. It looks for existing profiles under Manga, Moxim and Fluxo, in that order, and opens the first recognized profile without merging directories.

**Configurações → Armazenamento e dados → Pasta → Escolher pasta** creates a Servidores subdirectory in the selected location. Confirm with **Mover agora** to copy and verify data before switching over. An unavailable destination or a failed copy leaves the current directory in use. **Voltar ao padrão** moves the server files back. Application settings, metrics and updates stay under the original profile.

Under **Armazenamento e dados**, all four transfer controls start enabled and apply across all servers on this PC.

- **Baixar fotos de perfil** requests missing thumbnails automatically. Turn it off to stop requests. Existing verified copies remain usable until removed or expired. Re-enabling downloads resumes pending requests to eligible sources.
- **Compartilhar fotos em cache** lets other authorized members request verified thumbnails from this PC. Turning it off also cancels queued cache responses. The separate **Compartilhar foto** control in **Meu perfil** governs publication of your own image.
- **Baixar sons ao conectar** preloads missing effects. Disable it for manual downloads from a tile. Existing copies remain available.
- **Compartilhar sons em cache** lets authorized participants in the same server request copies of other members' sounds. Disabling it cancels those uploads. Your own uploads remain available.

Under **Cache**, choose 16–2,048 MiB and 1–90 days since last use. The defaults are 256 MiB and 30 days. Expired copies are removed on access, during periodic maintenance and when applying preferences. Storage pressure evicts the least recently used copies first. **Limpar cache → Confirmar limpeza** removes cached renditions while keeping selected photos, voice channel backgrounds, your sound uploads, settings, identities, invitations and chat histories. Opening a profile can regenerate its thumbnail.

**Por servidor** shows images, sounds and other file sizes. Totals cover encrypted file payloads. A shared object counts once on disk and once in each profile that uses it. Under **Servidores/Arquivos**, separate protected indexes bind file references to each server. Objects are addressed by content hash, verified on read and encrypted with Windows DPAPI. These indexes do not confer membership. Removing a server releases only its references. The chosen server folder also contains the general photo. Other application preferences stay with the Windows profile.

Device secrets and protected history remain tied to the Windows user account. The uninstaller preserves profile data. Never attach it to an issue. Forgetting a server on the owner's only device can permanently remove administrative access.

Per-server recording is optional and local. See [Connection check](#connection-check) for the separate startup measurements. The app can export JSON and CSV when requested. Review exports before sharing them. Refer to the [protocol security boundaries](protocol/conformance.md#security-boundaries) for transport and membership limits.
