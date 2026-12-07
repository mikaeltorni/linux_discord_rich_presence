"""Verify the vendored framework pin and manifest sha256 verification."""
import hashlib
import json
import os
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
support = root / '.installer-support'
manifest = json.loads((support / 'manifest.json').read_text())
for name, expected in manifest['files'].items():
    assert hashlib.sha256((support / name).read_bytes()).hexdigest() == expected, name
PIN = '33d7d1306ec15a46ac11523c540008efc132af08'
loader_source = (support / 'component_loader.sh').read_text()
assert f'ISC_FUNCTIONS_REF="${{ISC_FUNCTIONS_REF:-{PIN}}}"' in loader_source, 'component_loader.sh must default ISC_FUNCTIONS_REF to the pinned commit SHA'
assert 'isc_verify_sha256' in loader_source and '_isc_download_verified' in loader_source, 'loader must verify downloads against manifest.json'
runtime_source = (support / 'component_runtime.sh').read_text()
assert f'linux_installation_scripts_functions/{PIN}/component_menu.sh' in runtime_source, 'runtime must pin the menu download to the commit SHA'
assert '_isc_rt_verify_sha256 "$tmp" component_menu.sh' in runtime_source, 'runtime _isc_load_menu must verify the downloaded menu before sourcing'
probe = r'''
set -u
SUPPORT="$1"
PIN="$2"
source "$SUPPORT/component_loader.sh"
rc=0
[[ "${ISC_FUNCTIONS_REF:-}" == "$PIN" ]] || rc=1
isc_verify_sha256 "$SUPPORT/component_menu.sh" component_menu.sh >/dev/null 2>&1 || rc=1
if isc_verify_sha256 "$SUPPORT/component_menu.sh" component_runtime.sh >/dev/null 2>&1; then rc=1; fi
TMP="$(mktemp -d)"
cp "$SUPPORT/component_menu.sh" "$TMP/tampered.sh"
printf '# tampered\n' >> "$TMP/tampered.sh"
if isc_verify_sha256 "$TMP/tampered.sh" component_menu.sh >/dev/null 2>&1; then rc=1; fi
printf '{"files": {}}' > "$TMP/no-pin.json"
if ISC_MANIFEST="$TMP/no-pin.json" isc_verify_sha256 "$SUPPORT/component_menu.sh" component_menu.sh >/dev/null 2>&1; then rc=1; fi
if ISC_MANIFEST="$TMP/missing.json" isc_verify_sha256 "$SUPPORT/component_menu.sh" component_menu.sh >/dev/null 2>&1; then rc=1; fi
if ! ISC_MANIFEST="" isc_verify_sha256 "$SUPPORT/component_menu.sh" component_menu.sh >/dev/null 2>&1; then rc=1; fi
rm -rf "$TMP"
printf 'rc=%s\n' "$rc"
exit "$rc"
'''
probe_env = {key: value for key, value in os.environ.items() if key != 'ISC_FUNCTIONS_REF'}
probe_result = subprocess.run(['bash', '-c', probe, 'probe', str(support), PIN], capture_output=True, text=True, env=probe_env)
assert probe_result.returncode == 0, (probe_result.returncode, probe_result.stdout, probe_result.stderr)
print('PASS: loader pins the framework commit SHA and sha256-verifies against manifest.json fail-closed')
