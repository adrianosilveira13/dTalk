#!/usr/bin/env bash
# Optional, per-user installation of the extracted release. Never modify the profile.
set -euo pipefail
umask 077
cd -- "$(dirname -- "$0")"
version='@VERSION@'
# Match the desktop's locale precedence and English fallback. Support
# LANGUAGE lists, BCP 47 tags and POSIX locale names without changing LANG.
language=1
IFS=: read -r -a locales <<< "${LC_ALL:-${LC_MESSAGES:-${LANGUAGE:-${LANG:-en}}}}"
for locale in "${locales[@]}"; do
    locale="${locale%%[-_.@]*}"
    case "${locale,,}" in
        pt) language=0 ;;
        en) language=1 ;;
        es) language=2 ;;
        fr) language=3 ;;
        zh) language=4 ;;
        ja) language=5 ;;
        *) continue ;;
    esac
    break
done

# Arguments are pt-BR, en, es, fr, zh-Hans, ja. Paths are data, never formats.
message() {
    local -a translations=("$@")
    printf '%s\n' "${translations[language]}"
}

if (( EUID == 0 )); then
    message \
        "Execute este instalador na sua conta, sem sudo." \
        "Run this installer as your own user, without sudo." \
        "Ejecuta este instalador con tu cuenta, sin sudo." \
        "Lancez cet installateur depuis votre compte, sans sudo." \
        "请使用自己的账户运行安装程序，无需 sudo。" \
        "sudo を使わず、ご自身のアカウントでインストーラーを実行してください。" >&2
    exit 1
fi
if [[ "$(./Manga --version)" != "Manga $version" ]]; then
    message \
        "Extraia a pasta completa do Manga $version e tente de novo." \
        "Extract the entire Manga $version folder and try again." \
        "Extrae toda la carpeta de Manga $version e inténtalo de nuevo." \
        "Extrayez le dossier complet de Manga $version et réessayez." \
        "请完整解压 Manga $version 文件夹，然后重试。" \
        "Manga $version のフォルダー全体を展開してから、もう一度お試しください。" >&2
    exit 1
fi

base="$HOME/.local/opt"
app="$base/Manga-$version-x86_64"
menu="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
id=io.github.adrianosilveira13.Manga
if [[ "$app" != /* || "$menu" != /* || "$app" =~ [[:cntrl:]] ]]; then
    message \
        "O caminho da pasta pessoal ou do menu é inválido." \
        "The home or applications menu path is invalid." \
        "La ruta de la carpeta personal o del menú de aplicaciones no es válida." \
        "Le chemin du dossier personnel ou du menu des applications est invalide." \
        "主文件夹或应用程序菜单的路径无效。" \
        "ホームフォルダーまたはアプリケーションメニューのパスが無効です。" >&2
    exit 1
fi
mkdir -p -- "$base" "$menu"
# Prepare complete versioned files before changing the launcher's destination.
stage="$(mktemp -d "$base/.manga.XXXXXXXX")"
entry=""
trap 'rm -rf -- "$stage"; if [[ -n "$entry" ]]; then rm -f -- "$entry"; fi' EXIT
cp -R -- Manga Manga.png dfn3_ll.nnef.tar LEIA-ME.txt docs licencas "$stage/"
if [[ -e "$app" || -L "$app" ]]; then
    if [[ -L "$app" ]] || ! diff -qr -- "$stage" "$app" >/dev/null; then
        message \
            "Já existe uma pasta diferente em $app. Seus arquivos foram mantidos." \
            "A different folder already exists at $app. Your files are unchanged." \
            "Ya existe otra carpeta en $app. Se han conservado tus archivos." \
            "Un dossier différent existe déjà dans $app. Vos fichiers ont été conservés." \
            "$app 中已有其他文件夹。您的文件未被更改。" \
            "$app には別のフォルダーがあります。ファイルは変更されていません。" >&2
        exit 1
    fi
else
    mv -T -- "$stage" "$app"
fi

entry="$(mktemp "$menu/.manga.XXXXXXXX")"
# Escape the Exec argument first, then the desktop file's string value.
arg="$(printf '%s' "$app/Manga" | sed 's/[\\"$`]/\\&/g; s/%/%%/g; s/\\/\\\\/g')"
icon="$(printf '%s' "$app/Manga.png" | sed 's/\\/\\\\/g')"
# GLib checks the executable before expanding %% field codes. Keep the
# escaped path as an argument for that case so the launcher is discoverable.
launcher=""
if [[ "$app" == *%* ]]; then
    launcher="/usr/bin/env -- "
fi
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Manga
GenericName=Voice and text chat
GenericName[pt_BR]=Chat de voz e texto
GenericName[pt]=Chat de voz e texto
GenericName[es]=Chat de voz y texto
GenericName[fr]=Discussion vocale et textuelle
GenericName[zh]=语音和文字聊天
GenericName[ja]=ボイスチャットとテキストチャット
Exec=${launcher}"$arg"
Icon=$icon
Terminal=false
Categories=Network;InstantMessaging;Chat;
Keywords=Manga;dTalk;chat;voice;screen sharing;
Keywords[pt_BR]=Manga;dTalk;chat;voz;chamada;compartilhamento de tela;
Keywords[pt]=Manga;dTalk;chat;voz;chamada;compartilhamento de tela;
Keywords[es]=Manga;dTalk;chat;voz;llamada;compartir pantalla;
Keywords[fr]=Manga;dTalk;discussion;voix;appel;partage d’écran;
Keywords[zh]=Manga;dTalk;聊天;语音;通话;屏幕共享;
Keywords[ja]=Manga;dTalk;チャット;音声;通話;画面共有;
StartupWMClass=$id
EOF
mv -fT -- "$entry" "$menu/$id.desktop"
entry=""
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$menu" || true
fi
message \
    "Manga $version instalado em $app. Procure Manga no menu de aplicativos." \
    "Manga $version installed in $app. Look for Manga in the applications menu." \
    "Manga $version se ha instalado en $app. Busca Manga en el menú de aplicaciones." \
    "Manga $version est installé dans $app. Recherchez Manga dans le menu des applications." \
    "Manga $version 已安装到 $app。请在应用程序菜单中搜索 Manga。" \
    "Manga $version を $app にインストールしました。アプリケーションメニューで Manga を検索してください。"
