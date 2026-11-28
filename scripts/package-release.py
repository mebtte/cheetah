import argparse
import gzip
from pathlib import Path
import shutil
import tarfile
import zipfile


def write_tar_gz(binary: Path, destination: Path) -> None:
    # Fixed archive metadata keeps the published digest stable across retries.
    member = tarfile.TarInfo("cheetah")
    member.size = binary.stat().st_size
    member.mode = 0o755

    with destination.open("wb") as output, binary.open("rb") as source:
        with gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=0) as compressed:
            with tarfile.open(mode="w|", fileobj=compressed) as archive:
                archive.addfile(member, source)


def write_zip(binary: Path, destination: Path) -> None:
    # ZipInfo supplies a fixed timestamp and avoids inheriting input file metadata.
    member = zipfile.ZipInfo("cheetah.exe")
    member.create_system = 3
    member.external_attr = 0o100755 << 16
    member.compress_type = zipfile.ZIP_DEFLATED

    with zipfile.ZipFile(destination, "w") as archive, binary.open("rb") as source:
        with archive.open(member, "w") as output:
            shutil.copyfileobj(source, output)


def main() -> None:
    parser = argparse.ArgumentParser(description="Package Cheetah release executables")
    parser.add_argument("binary_dir", type=Path)
    parser.add_argument("release_dir", type=Path)
    args = parser.parse_args()

    binaries = sorted(path for path in args.binary_dir.glob("cheetah-*") if path.is_file())
    if not binaries:
        parser.error(f"No Cheetah executables in {args.binary_dir}")

    args.release_dir.mkdir(parents=True, exist_ok=True)
    for binary in binaries:
        if binary.suffix == ".exe":
            write_zip(binary, args.release_dir / f"{binary.stem}.zip")
        else:
            write_tar_gz(binary, args.release_dir / f"{binary.name}.tar.gz")


if __name__ == "__main__":
    main()
