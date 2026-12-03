#!/usr/bin/env bash
# components.sh - Component manifest for linux_discord_rich_presence.
#
# install.sh builds and installs the presence daemon core (ldrp_install_core)
# unconditionally, then routes execution through component_main from the
# shared component runtime. The single selectable component, "startup", is
# default-on: a plain install enables and starts the systemd user unit so the
# redacted Discord presence is active from login.
#
# Entry format: "id|label|default(on/off)|function[|detect_fn[|uninstall_fn]]".

ISC_REPO_NAME="linux_discord_rich_presence"
ISC_REPO_LABEL="Redacted Discord rich presence for ACC agent activity"
ISC_CORE=ldrp_install_core

ISC_COMPONENTS=(
  "startup|Start the presence daemon at login (systemd user unit, default on)|on|configure_startup|detect_startup|uninstall_startup"
)
