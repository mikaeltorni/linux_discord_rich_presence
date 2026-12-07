#!/usr/bin/env bash
# Exercise ACC bootstrap through the installer's prerequisite operation.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
sandbox="$(mktemp -d)"
trap 'rm -rf -- "$sandbox"' EXIT
export TARGET_HOME="$sandbox/home" SCRIPT_DIR="$sandbox/addon"
export ACC_TRACKER_STATE_DIR="$sandbox/tracker" ACC_TEST_CALLS="$sandbox/calls"
unset AGENT_COMMAND_CENTER_DIR
mkdir -p "$SCRIPT_DIR"
for owner in linux_agent_command_center agent_command_center; do
  mkdir "$sandbox/$owner"
  cat > "$sandbox/$owner/install.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
[[ "$*" == "--select agent_tracker" ]]
basename "$(dirname "$0")" >> "$ACC_TEST_CALLS"
mkdir -p "$ACC_TRACKER_STATE_DIR"
SH
done
source "$root/lib/presence_setup.sh"
ldrp_require_acc
[[ "$(cat "$ACC_TEST_CALLS")" == linux_agent_command_center ]]
ldrp_require_acc
[[ "$(wc -l < "$ACC_TEST_CALLS")" == 1 ]]
rm -rf -- "$ACC_TRACKER_STATE_DIR"
AGENT_COMMAND_CENTER_DIR="$sandbox/agent_command_center" ldrp_require_acc
[[ "$(tail -n 1 "$ACC_TEST_CALLS")" == agent_command_center ]]
rm -rf -- "$ACC_TRACKER_STATE_DIR" "$sandbox/linux_agent_command_center"
ldrp_require_acc
[[ "$(tail -n 1 "$ACC_TEST_CALLS")" == agent_command_center ]]
printf '%s\n' 'PASS: canonical ACC checkout, installed-state reuse, override, and legacy checkout compatibility'
