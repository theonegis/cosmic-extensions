#!/bin/bash
# Use the existing package queue and scan timer. Keep paused units paused.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
source ./install-common.sh
root=$(realpath ../..)
generic=${LINUX_CONFIG_TWEAK:-"$root/../linux-config-tweak"}
base=$HOME/.local/lib/desktop-appearance-manager
units=$HOME/.config/systemd/user
mkdir -p "$base" "$units"
printf '%s\n' "$root" >"$base/client-root"
install -Dm644 units/dam-scan.service.d/90-status-hub.conf "$units/dam-scan.service.d/90-status-hub.conf"
theme=colloid-tabler-icons
if [[ -f "$generic/$theme/theme.py" ]] && grep -q 'def refresh(' "$generic/$theme/theme.py"; then
    mkdir -p "$base/$theme"/{apps,tabler}
    install -m644 "$generic/$theme"/{theme.py,normalize.py,launchers.py,artwork.svg,pairs.txt,symbolic.txt} "$base/$theme/"
    for part in apps tabler; do
        install -m644 "$generic/$theme/$part"/* "$base/$theme/$part/"
    done
    install -Dm644 units/dam-scan.service.d/80-colloid-tabler.conf "$units/dam-scan.service.d/80-colloid-tabler.conf"
fi
if [[ -x "$HOME/.local/lib/wps-xwayland/launch" && -f "$generic/wps-office/maintain.py" ]]; then
    python3 -B "$generic/wps-office/maintain.py" --install
fi
activate=()
for name in clients wps-ui; do
    job=cosmic-local-build@$name
    if new_task "$job"; then
        activate+=("$job.timer" "$job.path")
    fi
    if [[ ! -L "$units/$job.service" ]]; then
        install -C -m644 "units/$job.service" "$units/"
    fi
done
for suffix in timer path; do
    file=cosmic-local-build@.$suffix
    [[ -e "$units/$file" || -L "$units/$file" ]] || install -m644 "maintenance/systemd/$file" "$units/"
done
systemctl --user daemon-reload
"$HOME/.local/bin/dam" maintain-performance
if (( ${#activate[@]} )); then
    systemctl --user enable --now "${activate[@]}"
fi
