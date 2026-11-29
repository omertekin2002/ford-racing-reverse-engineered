"""Game build identities and shared tool/cache path resolution.

Two builds, kept apart:
  * Ford Racing 3 Shuffle, the game under `game/` that the WebGL2 build and the
    Wine packages use: EXE_SIZE/EXE_SHA256, verified_exe() and
    analysis/game-file-manifest.json (SHUFFLE_MANIFEST).
  * The 2004 public Windows demo, which every byte-checked finding under
    analysis/ and the research edition are about: ARCHIVE_*, DEMO_EXE_SIZE/
    DEMO_EXE_SHA256, verified_demo_exe() and analysis/demo-file-manifest.json
    (DEMO_MANIFEST), acquired into inputs/ by `acquire_demo.py inputs --legacy-demo`.

Also resolves the tool and download-cache roots shared by the setup and build
scripts: an explicit flag wins, then FR3_TOOLS / FR3_CACHE, then XDG defaults.
"""
import hashlib
import os
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_GAME_DIR = REPO_ROOT / "game"
SHUFFLE_MANIFEST = REPO_ROOT / "analysis/game-file-manifest.json"
DEMO_MANIFEST = REPO_ROOT / "analysis/demo-file-manifest.json"

# Ford Racing 3 Shuffle executable identity (game/fr3.exe).
EXE_SIZE = 1_773_056
EXE_SHA256 = "6397bbb0fd09948cc1f91eb29f27767cd0621aa765ba748440e7a637ad6b41fb"
SHUFFLE_PAGE = "https://github.com/ZippyZolton/Ford-Racing-3-Shuffle"

# 2004 public Windows demo identity: the archive and its fr3.exe (inputs/fr3.exe).
ARCHIVE_SIZE = 37_080_961
ARCHIVE_SHA256 = "4bf96967022195519817d91f143c5e1c62e5879a95dd70f5a1cd00ba89b1f84c"
DEMO_EXE_SIZE = 1_782_784
DEMO_EXE_SHA256 = "87cc71d881a2723784097108ce2923fe8d0384ea6a8b03fad3e95c5cda52e8b3"
DEMO_PAGE = "https://www.moddb.com/games/ford-racing/downloads/ford-racing-3-demo"


def verified_bytes(path, size, sha256):
    data = Path(path).read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if len(data) != size or actual != sha256:
        raise ValueError(f"Identity mismatch: {path}: {len(data)} bytes, SHA-256 {actual}")
    return data


def verified_exe(path):
    """Return the bytes of Ford Racing 3 Shuffle's fr3.exe, refusing any other build."""
    return verified_bytes(path, EXE_SIZE, EXE_SHA256)


def verified_demo_exe(path):
    """Return the bytes of the 2004 demo's fr3.exe, refusing any other build."""
    return verified_bytes(path, DEMO_EXE_SIZE, DEMO_EXE_SHA256)


def _env_path(environ, name):
    value = environ.get(name, "").strip()
    return Path(value) if value else None


def _xdg_dir(environ, name, fallback):
    # The XDG spec says relative values are invalid and must be ignored.
    base = _env_path(environ, name)
    if base and base.is_absolute():
        return base
    home = _env_path(environ, "HOME") or Path.home()
    return home / fallback


def tools_root(explicit=None, environ=None):
    """Analysis tool root: flag, then FR3_TOOLS, then $XDG_DATA_HOME/fr3-tools."""
    if explicit is not None:
        return Path(explicit)
    environ = os.environ if environ is None else environ
    return _env_path(environ, "FR3_TOOLS") or _xdg_dir(environ, "XDG_DATA_HOME", ".local/share") / "fr3-tools"


def download_cache(explicit=None, environ=None):
    """Download cache: flag, then FR3_CACHE, then $XDG_CACHE_HOME/fr3/downloads."""
    if explicit is not None:
        return Path(explicit)
    environ = os.environ if environ is None else environ
    return _env_path(environ, "FR3_CACHE") or _xdg_dir(environ, "XDG_CACHE_HOME", ".cache") / "fr3" / "downloads"


def runtime_root(explicit=None, environ=None):
    """Wine release runtimes: flag, then <tools root>/runtime."""
    return Path(explicit) if explicit is not None else tools_root(environ=environ) / "runtime"


def web_tools_root(explicit=None, environ=None):
    """Browser build tools: flag, then FR3_WEB_TOOLS, then <tools root>/web."""
    if explicit is not None:
        return Path(explicit)
    environ = os.environ if environ is None else environ
    return _env_path(environ, "FR3_WEB_TOOLS") or tools_root(environ=environ) / "web"
