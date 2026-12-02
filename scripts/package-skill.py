#!/usr/bin/env python3
"""Package the agent skill for a release.

Usage: package-skill.py VERSION OUT_DIR [SKILL_DIR]

Writes doctopus-skill-VERSION.zip and doctopus-skill-VERSION.tar.gz to
OUT_DIR, each holding the skill folder (default: skills/doctopus) as
`doctopus/`, ready to unpack into an agent's skills folder or to upload
where an app takes skills as a zip file.

The archives are reproducible: entries are sorted, owned by no one, with
fixed permissions, and dated SOURCE_DATE_EPOCH, or else the time of the
last commit, so the same sources always give the same bytes.
"""

import gzip
import io
import os
import subprocess
import sys
import tarfile
import time
import zipfile
from pathlib import Path

NAME = "doctopus"


def main() -> None:
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__.strip().splitlines()[2])
    version, out = sys.argv[1], Path(sys.argv[2])
    root = Path(__file__).resolve().parent.parent
    skill = Path(sys.argv[3]) if len(sys.argv) == 4 else root / "skills" / NAME
    if not (skill / "SKILL.md").is_file():
        sys.exit(f"error: {skill} has no SKILL.md")
    # Zip files cannot hold dates before 1980.
    mtime = max(source_date(root), 315532800)

    dirs = sorted({p.relative_to(skill) for p in skill.rglob("*") if p.is_dir()})
    files = sorted(p.relative_to(skill) for p in skill.rglob("*") if p.is_file())
    out.mkdir(parents=True, exist_ok=True)
    stem = out / f"{NAME}-skill-{version}"

    with zipfile.ZipFile(f"{stem}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        date = time.gmtime(mtime)[:6]
        for rel in [Path()] + dirs:
            info = zipfile.ZipInfo(f"{(Path(NAME) / rel).as_posix()}/", date)
            info.external_attr = (0o40755 << 16) | 0x10
            archive.writestr(info, b"")
        for rel in files:
            info = zipfile.ZipInfo((Path(NAME) / rel).as_posix(), date)
            info.external_attr = 0o100644 << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, (skill / rel).read_bytes())

    with open(f"{stem}.tar.gz", "wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=mtime) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as archive:
                for rel in [Path()] + dirs:
                    archive.addfile(entry(Path(NAME) / rel, tarfile.DIRTYPE, 0o755, mtime))
                for rel in files:
                    data = (skill / rel).read_bytes()
                    info = entry(Path(NAME) / rel, tarfile.REGTYPE, 0o644, mtime)
                    info.size = len(data)
                    archive.addfile(info, io.BytesIO(data))

    for suffix in (".zip", ".tar.gz"):
        print(f"{stem}{suffix}")


def entry(path: Path, kind: bytes, mode: int, mtime: int) -> tarfile.TarInfo:
    info = tarfile.TarInfo(path.as_posix())
    info.type, info.mode, info.mtime = kind, mode, mtime
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def source_date(root: Path) -> int:
    if "SOURCE_DATE_EPOCH" in os.environ:
        return int(os.environ["SOURCE_DATE_EPOCH"])
    try:
        out = subprocess.run(
            ["git", "-C", str(root), "log", "-1", "--format=%ct"],
            capture_output=True, text=True, check=True,
        ).stdout.strip()
        return int(out)
    except (OSError, subprocess.CalledProcessError, ValueError):
        return 315532800


if __name__ == "__main__":
    main()
