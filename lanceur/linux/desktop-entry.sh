#!/usr/bin/env bash
# Adds (or removes with --remove) a desktop menu entry for the JLVI launcher window of this extracted folder:
# $XDG_DATA_HOME/applications/jlvi-lanceur.desktop (usually ~/.local/share/applications). Nothing else is changed.
# Run it again after moving the folder.
set -euo pipefail

die() { printf 'JLVI: %s\n' "$*" >&2; exit 1; }
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
[[ ${HOME:-} == /* ]] || die 'Set HOME to an absolute Linux path.'
[[ ${XDG_DATA_HOME:-} == /* ]] || XDG_DATA_HOME=$HOME/.local/share
entry=$XDG_DATA_HOME/applications/jlvi-lanceur.desktop

case ${1:-} in
    --remove)
        rm -f -- "$entry"
        echo "Removed $entry"
        exit 0 ;;
    '') ;;
    -h|--help) echo 'Usage: bash linux/desktop-entry.sh [--remove]'; exit 0 ;;
    *) die 'Unknown option. See --help.' ;;
esac

launcher=$root/launcher/jlvi-lanceur
icon=$root/launcher/jlvi.png
[[ -x $launcher ]] || die "Missing $launcher. Extract the complete archive."
# Desktop files quote with double quotes; refuse characters that would need more escaping.
[[ $root != *[\"\`\$\\%]* && $root != *$'\n'* ]] || die "Move JLVI to a folder whose path has no \" \` \$ \\ or % characters."
mkdir -p -- "${entry%/*}"
temp=$(mktemp -- "$entry.XXXXXX")
cat > "$temp" <<EOF
[Desktop Entry]
Type=Application
Name=JLVI
Comment=JLVI launcher
Exec="$launcher"
Path=$root/launcher
Icon=$icon
Terminal=false
Categories=Game;
StartupWMClass=jlvi-lanceur
EOF
chmod 644 -- "$temp"
mv -f -- "$temp" "$entry"
echo "Created $entry"
