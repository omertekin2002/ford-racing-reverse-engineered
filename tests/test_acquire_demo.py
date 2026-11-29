"""Synthetic tests for demo acquisition; nothing here downloads or reads the real demo."""
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import sys
import tempfile
import unittest
from unittest import mock
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import acquire_demo
from acquire_demo import DEMO_PAGE, acquire, download_links, extract_zip, fetch, verify_repo_game
import fr3_common
from fr3_common import verified_demo_exe, verified_exe
from setup_tools import HTTPSRedirect

START = "https://www.moddb.com/downloads/start/123"
MIRROR = "https://www.moddb.com/downloads/mirror/123/456"
FINAL = "https://mirror.example/files/fordracing3demo.zip"
PAYLOAD = b"synthetic Ford Racing 3 demo archive"
DEMO_EXE = b"synthetic 2004 demo fr3.exe"
SHUFFLE_EXE = b"synthetic Ford Racing 3 Shuffle fr3.exe"


def network_reached(*args, **kwargs):
    raise AssertionError("A synthetic acquisition test reached the network")


def setUpModule():
    for target in ("urllib.request.urlopen", "urllib.request.OpenerDirector.open"):
        patcher = mock.patch(target, network_reached)
        patcher.start()
        unittest.addModuleCleanup(patcher.stop)


def anchors(*hrefs):
    return "".join(f'<a href="{href}">link</a>' for href in hrefs).encode()


def patch_identity(test, payload):
    for name, value in (("ARCHIVE_SIZE", len(payload)), ("ARCHIVE_SHA256", hashlib.sha256(payload).hexdigest())):
        patcher = mock.patch.object(acquire_demo, name, value)
        patcher.start()
        test.addCleanup(patcher.stop)


def patch_executables(test):
    """Give the demo and Shuffle executable identities synthetic bytes, so the real binaries are never needed."""
    for name, data in (("DEMO_EXE", DEMO_EXE), ("EXE", SHUFFLE_EXE)):
        for suffix, value in (("_SIZE", len(data)), ("_SHA256", hashlib.sha256(data).hexdigest())):
            patcher = mock.patch.object(fr3_common, name + suffix, value)
            patcher.start()
            test.addCleanup(patcher.stop)


class NetworkGuardTests(unittest.TestCase):
    def test_https_fetch_hits_the_guard(self):
        with self.assertRaisesRegex(AssertionError, "reached the network"):
            fetch(DEMO_PAGE)


class DownloadLinksTests(unittest.TestCase):
    def test_resolve_relative_and_absolute_hrefs_against_final_url(self):
        page = '<a href="../mirror/123/456">mirror</a><a href="/downloads/start/9">start</a>'
        page += f'<a href="{MIRROR}">absolute</a><a href="//www.moddb.com/downloads/start/7">scheme-relative</a>'
        self.assertEqual(list(download_links(page, START)), [
            MIRROR,
            "https://www.moddb.com/downloads/start/9",
            MIRROR,
            "https://www.moddb.com/downloads/start/7",
        ])

    def test_reject_plain_http_and_other_hosts(self):
        page = anchors(
            "http://www.moddb.com/downloads/start/1",
            "https://moddb.com/downloads/start/1",
            "https://www.moddb.com.example.net/downloads/start/1",
            "https://cdn.www.moddb.com/downloads/start/1",
            "https://www.moddb.com@evil.example/downloads/start/1",
            "https://evil.example/downloads/mirror/1/2",
            "ftp://www.moddb.com/downloads/start/1",
        ).decode()
        self.assertEqual(list(download_links(page, DEMO_PAGE)), [])

    def test_reject_relative_href_on_plain_http_page(self):
        self.assertEqual(list(download_links('<a href="/downloads/start/1">x</a>', "http://www.moddb.com/games/x")), [])

    def test_reject_paths_outside_download_prefixes(self):
        page = anchors(
            "/downloads/startx/1",
            "/downloads/start",
            "/downloads/",
            "/downloads/mirrors/1",
            "/games/ford-racing/downloads/start/1",
            "/members/downloads/mirror/1/2",
            "ford-racing-3-demo",
        ).decode()
        self.assertEqual(list(download_links(page, DEMO_PAGE)), [])

    def test_ignore_anchors_without_href_and_other_tags(self):
        page = '<a>none</a><a href="">empty</a><a name="/downloads/start/1">named</a>'
        page += '<link href="/downloads/start/2"><img src="/downloads/start/3">'
        self.assertEqual(list(download_links(page, DEMO_PAGE)), [])


class FetchTests(unittest.TestCase):
    def test_reject_non_https_before_network(self):
        for url in ("http://www.moddb.com/downloads/start/1", "ftp://www.moddb.com/x", "file:///etc/passwd"):
            with self.subTest(url=url), self.assertRaisesRegex(ValueError, "Acquisition requires HTTPS"):
                fetch(url)


class HTTPSRedirectTests(unittest.TestCase):
    def setUp(self):
        self.request = urllib.request.Request(START)

    def test_refuse_redirect_to_plain_http(self):
        with self.assertRaisesRegex(ValueError, "Refusing non-HTTPS tool download redirect"):
            HTTPSRedirect().redirect_request(self.request, None, 302, "Found", {}, "http://mirror.example/demo.zip")

    def test_allow_redirect_to_https(self):
        redirected = HTTPSRedirect().redirect_request(self.request, None, 302, "Found", {}, FINAL)
        self.assertEqual(redirected.full_url, FINAL)


class AcquireTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.destination = self.root / "inputs" / "fordracing3demo.zip"
        patch_identity(self, PAYLOAD)
        self.pages = {}
        self.fetched = []
        patcher = mock.patch.object(acquire_demo, "fetch", self.fake_fetch)
        patcher.start()
        self.addCleanup(patcher.stop)

    def fake_fetch(self, url):
        self.fetched.append(url)
        response = self.pages.get(url)
        if response is None:
            raise AssertionError(f"Unexpected fetch: {url}")
        if isinstance(response, Exception):
            raise response
        return response

    def test_follow_start_and_mirror_links_to_archive(self):
        self.pages = {
            DEMO_PAGE: (anchors("/downloads/start/123"), DEMO_PAGE),
            START: (anchors("/downloads/mirror/123/456"), START),
            MIRROR: (PAYLOAD, FINAL),
        }
        result = acquire(self.destination)
        self.assertEqual(result, {"mode": "download", "source_page": DEMO_PAGE, "download_url": FINAL})
        self.assertEqual(self.fetched, [DEMO_PAGE, START, MIRROR])
        self.assertEqual(self.destination.read_bytes(), PAYLOAD)
        self.assertEqual(list(self.destination.parent.iterdir()), [self.destination])

    def test_start_from_explicit_url(self):
        self.pages = {MIRROR: (PAYLOAD, FINAL)}
        self.assertEqual(acquire(self.destination, MIRROR)["download_url"], FINAL)
        self.assertEqual(self.fetched, [MIRROR])

    def test_resolve_links_against_redirected_url(self):
        self.pages = {
            DEMO_PAGE: (anchors("start/123"), "https://www.moddb.com/downloads/"),
            START: (PAYLOAD, FINAL),
        }
        self.assertEqual(acquire(self.destination)["mode"], "download")
        self.assertEqual(self.fetched, [DEMO_PAGE, START])

    def test_skip_seen_urls(self):
        self.pages = {
            DEMO_PAGE: (anchors("/downloads/start/123", "/downloads/start/123"), DEMO_PAGE),
            START: (anchors("/downloads/start/123", "/downloads/mirror/123/456"), START),
            MIRROR: (PAYLOAD, FINAL),
        }
        acquire(self.destination)
        self.assertEqual(self.fetched, [DEMO_PAGE, START, MIRROR])

    def test_keep_links_before_a_malformed_href(self):
        self.pages = {
            DEMO_PAGE: (anchors("/downloads/start/123", "https://[malformed/downloads/start/1"), DEMO_PAGE),
            START: (PAYLOAD, FINAL),
        }
        self.assertEqual(acquire(self.destination)["download_url"], FINAL)
        self.assertEqual(self.fetched, [DEMO_PAGE, START])

    def test_stop_after_twelve_distinct_urls(self):
        starts = [f"https://www.moddb.com/downloads/start/{n}" for n in range(20)]
        self.pages = {DEMO_PAGE: (anchors(*starts), DEMO_PAGE)}
        self.pages.update({url: (b"<p>no links</p>", url) for url in starts})
        self.pages[starts[-1]] = (PAYLOAD, FINAL)
        with self.assertRaisesRegex(RuntimeError, "Demo acquisition failed"):
            acquire(self.destination)
        self.assertEqual(self.fetched, [DEMO_PAGE, *starts[:11]])
        self.assertFalse(self.destination.exists())

    def test_report_every_per_url_error(self):
        other = "https://www.moddb.com/downloads/start/124"
        self.pages = {
            DEMO_PAGE: (anchors(START, other, "/downloads/mirror/1/1"), DEMO_PAGE),
            START: OSError("connection reset"),
            other: ValueError("Refusing a redirect away from HTTPS"),
            "https://www.moddb.com/downloads/mirror/1/1": (b"<p>no links</p>", FINAL),
        }
        with self.assertRaises(RuntimeError) as caught:
            acquire(self.destination)
        self.assertEqual(str(caught.exception), "\n".join([
            "Demo acquisition failed:",
            f"{START}: connection reset",
            f"{other}: Refusing a redirect away from HTTPS",
            "https://www.moddb.com/downloads/mirror/1/1: no matching demo archive or download links",
        ]))

    def test_reject_page_without_links(self):
        self.pages = {DEMO_PAGE: (b"<p>Demo removed</p>", DEMO_PAGE)}
        with self.assertRaisesRegex(RuntimeError, "ford-racing-3-demo: no matching demo archive or download links"):
            acquire(self.destination)

    def test_write_nothing_for_wrong_hash_of_right_size(self):
        wrong = bytes(reversed(PAYLOAD))
        self.assertEqual(len(wrong), len(PAYLOAD))
        self.pages = {DEMO_PAGE: (anchors(START), DEMO_PAGE), START: (wrong, FINAL)}
        with self.assertRaisesRegex(RuntimeError, "no matching demo archive or download links"):
            acquire(self.destination)
        self.assertFalse(self.destination.parent.exists())

    def test_verify_existing_archive_without_downloading(self):
        self.destination.parent.mkdir()
        self.destination.write_bytes(PAYLOAD)
        self.assertEqual(acquire(self.destination), {"mode": "verified_local_archive", "source_page": DEMO_PAGE})
        self.assertEqual(self.fetched, [])

    def test_reject_corrupt_existing_archive(self):
        self.destination.parent.mkdir()
        corrupt = PAYLOAD[:-1] + b"?"
        self.destination.write_bytes(corrupt)
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            acquire(self.destination)
        self.assertEqual(self.fetched, [])
        self.assertEqual(self.destination.read_bytes(), corrupt)


def zip_bytes(*members):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as zipped:
        for member, data in members:
            zipped.writestr(member, data)
    return buffer.getvalue()


def declare_sizes(data, size):
    """Rewrite every central-directory uncompressed size without storing that much data."""
    data = bytearray(data)
    offset = data.find(b"PK\x01\x02")
    while offset != -1:
        struct.pack_into("<I", data, offset + 24, size)
        offset = data.find(b"PK\x01\x02", offset + 4)
    return bytes(data)


class ExtractZipTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.archive = self.root / "fordracing3demo.zip"
        self.destination = self.root / "installer"

    def write_archive(self, data):
        self.archive.write_bytes(data)
        patch_identity(self, data)

    def assert_rejected(self, data, message):
        self.write_archive(data)
        with self.assertRaisesRegex(ValueError, message):
            extract_zip(self.archive, self.destination)
        self.assertFalse(self.destination.exists())

    def test_extract_tree_with_backslash_names(self):
        self.write_archive(zip_bytes(
            ("Setup/", b""),
            ("Setup/data1.cab", b"cab"),
            ("Setup\\Disk1\\setup.exe", b"exe"),
            ("readme.txt", b"text"),
        ))
        extract_zip(self.archive, self.destination)
        self.assertEqual((self.destination / "Setup/data1.cab").read_bytes(), b"cab")
        self.assertEqual((self.destination / "Setup/Disk1/setup.exe").read_bytes(), b"exe")
        self.assertEqual((self.destination / "readme.txt").read_bytes(), b"text")
        self.assertEqual(sorted(p.relative_to(self.destination).as_posix() for p in self.destination.rglob("*")), [
            "Setup", "Setup/Disk1", "Setup/Disk1/setup.exe", "Setup/data1.cab", "readme.txt",
        ])

    def test_reject_identity_mismatch(self):
        self.archive.write_bytes(zip_bytes(("readme.txt", b"text")))
        patch_identity(self, zip_bytes(("readme.txt", b"other")))
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            extract_zip(self.archive, self.destination)
        self.assertFalse(self.destination.exists())

    def test_reject_unsafe_paths(self):
        for index, name in enumerate(("/abs/file", "../escape", "Setup/../../escape", "C:/Windows/file", "C:file", "..\\escape", "Setup\\..\\..\\escape", "\\abs\\file")):
            with self.subTest(name=name):
                self.destination = self.root / f"installer-{index}"
                self.assert_rejected(zip_bytes(("readme.txt", b"text"), (name, b"x")), "Unsafe ZIP path: " + re.escape(name))

    def test_reject_symlink_members(self):
        link = zipfile.ZipInfo("Setup/link")
        link.external_attr = 0o120777 << 16
        self.assert_rejected(zip_bytes(("readme.txt", b"text"), (link, b"/etc/passwd")), "ZIP symlinks are not supported")

    def test_reject_declared_total_over_limit(self):
        # Each member is under the limit; together they exceed it.
        data = declare_sizes(zip_bytes(("a.bin", b"a"), ("b.bin", b"b")), 100_000_001)
        self.write_archive(data)
        self.assertEqual([m.file_size for m in zipfile.ZipFile(self.archive).infolist()], [100_000_001, 100_000_001])
        with self.assertRaisesRegex(ValueError, "Installer ZIP exceeds extraction limit"):
            extract_zip(self.archive, self.destination)
        self.assertFalse(self.destination.exists())

    def test_rerun_over_identical_extraction(self):
        self.write_archive(zip_bytes(("Setup/data1.cab", b"cab"), ("readme.txt", b"text")))
        extract_zip(self.archive, self.destination)
        extract_zip(self.archive, self.destination)
        self.assertEqual((self.destination / "Setup/data1.cab").read_bytes(), b"cab")

    def test_reject_differing_existing_file(self):
        self.write_archive(zip_bytes(("Setup/data1.cab", b"cab")))
        existing = self.destination / "Setup/data1.cab"
        existing.parent.mkdir(parents=True)
        existing.write_bytes(b"owner's file")
        with self.assertRaisesRegex(ValueError, "Existing installer file differs"):
            extract_zip(self.archive, self.destination)
        self.assertEqual(existing.read_bytes(), b"owner's file")


class ExecutableIdentityTests(unittest.TestCase):
    def setUp(self):
        patch_executables(self)
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.demo, self.shuffle = Path(directory.name) / "demo.exe", Path(directory.name) / "shuffle.exe"
        self.demo.write_bytes(DEMO_EXE)
        self.shuffle.write_bytes(SHUFFLE_EXE)

    def test_the_demo_identity_accepts_only_the_demo(self):
        self.assertEqual(verified_demo_exe(self.demo), DEMO_EXE)
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            verified_demo_exe(self.shuffle)

    def test_the_shuffle_identity_accepts_only_shuffle(self):
        self.assertEqual(verified_exe(self.shuffle), SHUFFLE_EXE)
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            verified_exe(self.demo)


class PinnedIdentityTests(unittest.TestCase):
    def test_the_demo_and_shuffle_pins_are_two_different_builds(self):
        self.assertEqual((fr3_common.DEMO_EXE_SIZE, fr3_common.DEMO_EXE_SHA256),
                         (1_782_784, "87cc71d881a2723784097108ce2923fe8d0384ea6a8b03fad3e95c5cda52e8b3"))
        self.assertEqual((fr3_common.EXE_SIZE, fr3_common.EXE_SHA256),
                         (1_773_056, "6397bbb0fd09948cc1f91eb29f27767cd0621aa765ba748440e7a637ad6b41fb"))
        self.assertEqual(fr3_common.DEMO_MANIFEST, fr3_common.REPO_ROOT / "analysis/demo-file-manifest.json")
        self.assertEqual(fr3_common.SHUFFLE_MANIFEST, fr3_common.REPO_ROOT / "analysis/game-file-manifest.json")


class RepoGameTests(unittest.TestCase):
    def setUp(self):
        patch_executables(self)
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.game = self.root / "game"
        self.game.mkdir()

    def manifest(self, data):
        path = self.root / "manifest.json"
        path.write_text(json.dumps([{"path": "fr3.exe", "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}]))
        return path

    def test_verify_repo_game_accepts_shuffle(self):
        (self.game / "fr3.exe").write_bytes(SHUFFLE_EXE)
        self.assertEqual(verify_repo_game(self.game, self.manifest(SHUFFLE_EXE)), 1)

    def test_verify_repo_game_refuses_the_demo(self):
        (self.game / "fr3.exe").write_bytes(DEMO_EXE)
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            verify_repo_game(self.game, self.manifest(DEMO_EXE))

    def test_verify_repo_game_defaults_to_the_shuffle_manifest(self):
        self.assertEqual(verify_repo_game.__defaults__, (fr3_common.DEFAULT_GAME_DIR, None))
        self.assertEqual(acquire_demo.SHUFFLE_MANIFEST, fr3_common.REPO_ROOT / "analysis/game-file-manifest.json")


class MainTests(unittest.TestCase):
    """acquire_demo.py's command line, with the CAB extraction faked and no network."""

    def setUp(self):
        patch_executables(self)
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.inputs = self.root / "inputs"
        self.supplied = self.root / "supplied.zip"
        self.supplied.write_bytes(zip_bytes(("Setup/data1.cab", b"cab"), ("readme.txt", b"text")))
        patch_identity(self, self.supplied.read_bytes())
        self.unshield_calls = []
        self.unshield_output = DEMO_EXE
        patcher = mock.patch.object(acquire_demo.subprocess, "run", self.unshield)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.shuffle_verified = []
        patcher = mock.patch.object(acquire_demo, "verify_repo_game", lambda root: self.shuffle_verified.append(root) or 1)
        patcher.start()
        self.addCleanup(patcher.stop)

    def unshield(self, argv, check):
        self.unshield_calls.append(argv)
        game = Path(argv[argv.index("-d") + 1]) / "Program_Executable_Files"
        game.mkdir(parents=True)
        (game / "fr3.exe").write_bytes(self.unshield_output)

    def main(self, *argv):
        output = io.StringIO()
        with mock.patch.object(sys, "argv", ["acquire_demo.py", *map(str, argv)]), \
                mock.patch("sys.stdout", output):
            acquire_demo.main()
        return output.getvalue()

    def test_fresh_inputs_then_a_reuse_run(self):
        self.main(self.inputs, "--legacy-demo", "--archive", self.supplied)
        self.assertEqual(len(self.unshield_calls), 1)
        self.assertEqual((self.inputs / "fr3.exe").read_bytes(), DEMO_EXE)
        self.assertEqual(json.loads((self.inputs / "provenance.json").read_text())["mode"], "verified_local_archive")
        out = self.main(self.inputs, "--legacy-demo")
        self.assertIn("Reusing existing extraction", out)
        self.assertEqual(len(self.unshield_calls), 1, "a reuse run does not extract again")
        self.assertEqual(self.shuffle_verified, [])

    def test_a_reused_demo_destination_is_never_checked_as_shuffle(self):
        self.main(self.inputs, "--legacy-demo", "--archive", self.supplied)
        out = self.main(self.inputs)
        self.assertIn("Reusing existing extraction", out)
        self.assertEqual(self.shuffle_verified, [])

    def test_a_shuffle_executable_in_the_demo_is_refused(self):
        self.unshield_output = SHUFFLE_EXE
        with self.assertRaisesRegex(ValueError, "Identity mismatch"):
            self.main(self.inputs, "--legacy-demo", "--archive", self.supplied)
        self.assertFalse((self.inputs / "fr3.exe").exists())

    def test_a_game_tree_is_verified_as_shuffle(self):
        game = self.root / "game"
        game.mkdir()
        (game / "fr3.exe").write_bytes(SHUFFLE_EXE)
        out = self.main(game)
        self.assertEqual(self.shuffle_verified, [game])
        self.assertIn("Verified Ford Racing 3 Shuffle", out)
        self.assertEqual(self.unshield_calls, [])


if __name__ == "__main__":
    unittest.main()
