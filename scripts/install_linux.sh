#!/usr/bin/env bash
# Optional, per-user installation of the extracted release. Never modify the profile.
set -euo pipefail
umask 077
cd -- "$(dirname -- "$0")"
version='@VERSION@'
if (( EUID == 0 )); then
    echo "Execute este instalador na sua conta, sem sudo." >&2
    exit 1
fi
if [[ "$(./Manga --version)" != "Manga $version" ]]; then
    echo "Extraia a pasta completa do Manga $version e tente de novo." >&2
    exit 1
fi

base="$HOME/.local/opt"
app="$base/Manga-$version-x86_64"
menu="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
id=io.github.adrianosilveira13.Manga
if [[ "$app" != /* || "$menu" != /* || "$app" =~ [[:cntrl:]] ]]; then
    echo "O caminho da pasta pessoal ou do menu é inválido." >&2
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
        echo "Já existe uma pasta diferente em $app. Seus arquivos foram mantidos." >&2
        exit 1
    fi
else
    mv -T -- "$stage" "$app"
fi

entry="$(mktemp "$menu/.manga.XXXXXXXX")"
# Escape the Exec argument first, then the desktop file's string value.
arg="$(printf '%s' "$app/Manga" | sed 's/[\\"$`]/\\&/g; s/%/%%/g; s/\\/\\\\/g')"
icon="$(printf '%s' "$app/Manga.png" | sed 's/\\/\\\\/g')"
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Manga
GenericName=Voice and text chat
GenericName[pt_BR]=Chat de voz e texto
Exec="$arg"
Icon=$icon
Terminal=false
Categories=Network;InstantMessaging;Chat;
Keywords=Manga;dTalk;chat;voice;screen sharing;
Keywords[pt_BR]=Manga;dTalk;chat;voz;chamada;compartilhamento de tela;
StartupWMClass=$id
EOF
mv -fT -- "$entry" "$menu/$id.desktop"
entry=""
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$menu" || true
fi
echo "Manga $version instalado em $app. Procure Manga no menu de aplicativos."
