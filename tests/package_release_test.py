import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile


SCRIPT = Path(__file__).resolve().parents[1] / "scripts/package-release.py"
UNIX_TARGETS = ("cheetah-linux-amd64", "cheetah-linux-arm64", "cheetah-macos-arm64")
WINDOWS_TARGETS = ("cheetah-windows-amd64", "cheetah-windows-arm64")


class PackageReleaseTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="cheetah-package-test-")
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.binaries = root / "binaries"
        self.release = root / "release"
        self.binaries.mkdir()

        for target in UNIX_TARGETS:
            binary = self.binaries / target
            binary.write_bytes(target.encode())
            binary.chmod(0o644)  # Artifact downloads reset executable permissions.
        for target in WINDOWS_TARGETS:
            (self.binaries / f"{target}.exe").write_bytes(target.encode())

    def package(self):
        subprocess.run(
            [sys.executable, str(SCRIPT), str(self.binaries), str(self.release)],
            check=True,
        )

    def test_packages_each_target_with_its_canonical_executable_name(self):
        self.package()
        self.assertCountEqual(
            [asset.name for asset in self.release.iterdir()],
            [f"{target}.tar.gz" for target in UNIX_TARGETS]
            + [f"{target}.zip" for target in WINDOWS_TARGETS],
        )

        for target in UNIX_TARGETS:
            with self.subTest(target=target), tarfile.open(self.release / f"{target}.tar.gz") as archive:
                self.assertEqual(archive.getnames(), ["cheetah"])
                self.assertEqual(archive.getmember("cheetah").mode, 0o755)
                with archive.extractfile("cheetah") as executable:
                    self.assertEqual(executable.read(), target.encode())

        for target in WINDOWS_TARGETS:
            with self.subTest(target=target), zipfile.ZipFile(self.release / f"{target}.zip") as archive:
                self.assertEqual(archive.namelist(), ["cheetah.exe"])
                self.assertEqual(archive.read("cheetah.exe"), target.encode())

    def test_ignores_input_metadata_when_repackaging(self):
        self.package()
        original = {asset.name: asset.read_bytes() for asset in self.release.iterdir()}

        for binary in self.binaries.iterdir():
            binary.chmod(0o755)
            os.utime(binary, (1_700_000_000, 1_700_000_000))

        self.package()
        self.assertEqual(
            {asset.name: asset.read_bytes() for asset in self.release.iterdir()}, original
        )


if __name__ == "__main__":
    unittest.main()
