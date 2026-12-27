#!/bin/sh
set -eu
cd "$(dirname "$0")"
install -d "$HOME/.local/lib/nitroshot"
install -m755 nitroclip nitroselect "$HOME/.local/lib/nitroshot/"
install -d "$HOME/.local/bin" "$HOME/.local/share/applications"
install -m755 nitroshot nitroshot-painel "$HOME/.local/bin/"
if [ -x nitroshot-edit ] && [ -x nitroshot-record ]; then
    install -m755 nitroshot-edit nitroshot-record "$HOME/.local/bin/"
fi
sed "s|@HOME@/|$HOME/|g" native.desktop > "$HOME/.local/share/applications/nitroshot.desktop"
kbuildsycoca6
