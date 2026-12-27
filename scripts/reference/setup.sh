#!/bin/bash
# Builds artifacts/reference: the original game under Wine plus its Watcom-ABI decompilation.
# Needs (Debian/Ubuntu): xvfb xdotool imagemagick mesa-vulkan-drivers libgl1-mesa-dri gstreamer1.0-libav, and a kernel with IA32 emulation.
set -euo pipefail
R=$(cd "$(dirname "$0")/../.." && pwd); S=${FR3_REF_ROOT:-$R/artifacts/reference}; T=${FR3_TOOLS:-$HOME/.local/share/fr3-tools}
mkdir -p "$S/ghidra/pw" "$S/ghidra/wat" "$S/ghidra/project" "$S/ghidra/export" "$S/inst"
python3 "$R/scripts/setup_tools.py"; python3 "$R/scripts/setup_release_tools.py" --platform linux
"$T/venv/bin/pip" install -q unicorn capstone numpy pillow
L=$T/ghidra_10.3.3_PUBLIC/Ghidra/Processors/x86/data/languages; cp "$R/scripts/reference/x86watcom.cspec" "$L/"
grep -q x86watcom "$L/x86.ldefs" || sed -i '0,/<compiler name="golang" spec="x86-32-golang.cspec"/s//<compiler name="Watcom" spec="x86watcom.cspec" id="watcom"\/>\n    &/' "$L/x86.ldefs"
gh() { JAVA_HOME=$(ls -d "$T"/jdk*) JAVA_TOOL_OPTIONS="-Duser.home=$T/state" "$T/ghidra_10.3.3_PUBLIC/support/analyzeHeadless" "$@"; }
[ -s "$S/ghidra/wat/status.json" ] || gh "$S/ghidra/pw" FR3W -import "$R/game/fr3.exe" -processor x86:LE:32:default -cspec watcom -scriptPath "$R/scripts;$R/scripts/reference" -preScript WatcomOptions.java -postScript ExportFord.java "$S/ghidra/wat" > "$S/ghidra/logw.txt" 2>&1
[ -s "$S/ghidra/export/status.json" ] || gh "$S/ghidra/project" FR3Full -import "$R/game/fr3.exe" -processor x86:LE:32:default -cspec windows -scriptPath "$R/scripts" -postScript ExportFord.java "$S/ghidra/export" > "$S/ghidra/log.txt" 2>&1
if [ ! -d "$S/fr3run" ]; then
  cp -r "$R/game" "$S/fr3run"
  # play_movie (0x42ffb0) -> RET in this private copy only: Wine cannot build the game's WMV graph
  printf '\xc3' | dd of="$S/fr3run/fr3.exe" bs=1 seek=$((0x42ffb0 - 0x401000 + 0x400)) conv=notrunc status=none
fi
[ -d "$S/wp" ] || WINEPREFIX=$S/wp WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d" xvfb-run -a "$T/runtime/wine-11.0-amd64-wow64/bin/wine" wineboot -u
echo "reference ready: $S"
