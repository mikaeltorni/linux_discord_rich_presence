#!/usr/bin/env bash
# install.sh - Install linux-discord-rich-presence, the redacted Discord rich
# presence addon for ACC (Agent Command Center) agent activity on Linux.
#
# The core (ldrp_install_core) always runs: it verifies the ACC tracker state
# prerequisite (bootstrapping only the agent_tracker base component through the
# owning linux_agent_command_center installer when a sibling checkout exists), builds
# the Rust daemon, installs the binary to ~/.local/bin, and installs the
# systemd user unit. The default-on "startup" component then enables and starts
# that unit so the presence is active from login.
#
# Usage:
#   bash install.sh                   # interactive component menu (TTY), else defaults
#   bash install.sh --default         # core + every default-on component, no prompts
#   bash install.sh --all             # core + every component, no prompts
#   bash install.sh --select ID,...   # core + only the listed component ids
#   bash install.sh --reconfigure ID,... # re-apply the listed components
#   bash install.sh --uninstall ID,...   # reverse the listed components
#   bash install.sh --list-components # machine-readable component list (no effects)
#   bash install.sh --detect          # component receipt state (no effects)
#   bash install.sh --export-selection # resolved selection JSON (no effects)
#   bash install.sh --help            # usage
# Discovery, help and export modes are side-effect free; unknown or malformed
# ids are rejected before any install or uninstall effect.

set -euo pipefail

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export TARGET_USER TARGET_HOME SCRIPT_DIR

# The master install chain may invoke this under sudo; target the desktop user.
if [[ ${EUID} == 0 && -n ${SUDO_USER:-} && $SUDO_USER != root ]]; then
  exec sudo -H -u "$SUDO_USER" bash "$0" "$@"
fi

# Load the shared installer component framework from this repo's generated,
# licensed support package (provenance and hashes in .installer-support/
# manifest.json). ISC_FUNCTIONS_DIR remains an explicit development override.
FRAMEWORK_DIR="${ISC_FUNCTIONS_DIR:-$SCRIPT_DIR/.installer-support}"
if [[ ! -f "$FRAMEWORK_DIR/component_loader.sh" ]]; then
  printf 'ERROR: installer support missing: %s\n' "$FRAMEWORK_DIR" >&2
  printf '       Set ISC_FUNCTIONS_DIR to a linux_installation_scripts_functions checkout.\n' >&2
  exit 1
fi
export ISC_COMPONENT_LIB_DIR="$FRAMEWORK_DIR"
# shellcheck source=.installer-support/component_loader.sh
source "$FRAMEWORK_DIR/component_loader.sh"
isc_load_helpers
isc_activate_components

# shellcheck source=lib/presence_setup.sh
source "$SCRIPT_DIR/lib/presence_setup.sh"
# shellcheck source=installer/components.sh
source "$SCRIPT_DIR/installer/components.sh"

component_main "$@"
