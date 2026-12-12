#!/usr/bin/env bash
# Verify dependency installation through the real Discord installer CLI.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
counter="${CODEX_TOKEN_COUNTER_DIR:-$root/../linux_codex_token_counter_dep}"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
mkdir -p "$scratch/owner" "$scratch/home" "$scratch/bin"
cp -r -- "$root/install.sh" "$root/installer" "$root/lib" "$root/systemd" "$root/.installer-support" "$scratch/owner/"
export HOME="$scratch/home" PATH="$scratch/bin:$PATH" CODEX_TOKEN_COUNTER_DIR="$counter"
unset DBUS_SESSION_BUS_ADDRESS ACC_TRACKER_STATE_DIR

cat > "$scratch/bin/getent" <<'SH'
#!/usr/bin/env bash
printf '%s:x:1000:1000::%s:/bin/bash\n' "$2" "$HOME"
SH
cat > "$scratch/bin/cargo" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
test -x "$HOME/.local/bin/linux_codex_token_counter.py"
mkdir -p target/release
printf '#!/bin/sh\nexit 0\n' > target/release/linux-discord-rich-presence
SH
chmod +x "$scratch/bin/getent" "$scratch/bin/cargo"

bash "$scratch/owner/install.sh" --list-components
test ! -e "$HOME/.local/bin/linux_codex_token_counter.py"
CODEX_TOKEN_COUNTER_DIR="$scratch/missing" bash "$scratch/owner/install.sh" --select '' && exit 1
test ! -e "$HOME/.local/bin/linux-discord-rich-presence"
bash "$scratch/owner/install.sh" --select ''
cmp "$counter/linux_codex_token_counter.py" "$HOME/.local/bin/linux_codex_token_counter.py"
test -x "$HOME/.local/bin/linux-discord-rich-presence"
test ! -e "$HOME/.local/state/codex-agent-tracker"
CODEX_TOKEN_COUNTER_DIR="$scratch/missing" bash "$scratch/owner/install.sh" --select ''
printf 'PASS: fresh core install and installed dependency reuse without ACC\n'
