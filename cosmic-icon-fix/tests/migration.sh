#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
export HOME="$(mktemp -d "$PWD/build/migration-XXXXXX")"
export XDG_CONFIG_HOME="$HOME/.config"
legacy="$HOME/.local/lib/cosmic-workspaces-icons"
base="$HOME/.local/lib/cosmic-icon-fix"
entry="$HOME/.local/bin/cosmic-workspaces"
mkdir -p "$legacy" "$XDG_CONFIG_HOME" "$(dirname "$entry")"
cp version "$legacy/version"
printf '#!/bin/sh\necho migrated\n' >"$legacy/cosmic-workspaces"
chmod +x "$legacy/cosmic-workspaces"
touch "$legacy/before-shared-icons" "$XDG_CONFIG_HOME/disable-cosmic-workspaces-icons"
echo custom >"$entry"
if ./install.sh --migrate; then exit 1; fi
[[ $(cat "$entry") == custom && -d $legacy ]]
sed 's/cosmic-icon-fix/cosmic-workspaces-icons/g' launcher >"$entry"
mkdir "$base"
if ./install.sh --migrate; then exit 1; fi
[[ -d $legacy ]]
mv "$base" "$HOME/conflict"
./install.sh --migrate
./install.sh --migrate
cmp "$entry" launcher
[[ ! -e $legacy && -f $base/before-shared-icons && -f $XDG_CONFIG_HOME/disable-cosmic-icon-fix ]]
mv "$XDG_CONFIG_HOME/disable-cosmic-icon-fix" "$HOME/flag"
[[ $("$entry") == migrated ]]
./install.sh --remove
[[ ! -e $entry && -f $base/launcher.disabled ]]
echo PASS
