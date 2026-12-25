#!/usr/bin/env python3
"""Packages release binaries into an archive with a SHA256 file (adr/0018 §4, T063).

The archive is `<name>-<version>-<target>.tar.gz` (`.zip` for Windows targets). It holds one folder of the same name with the
binaries, README.md, LICENSE-MIT, LICENSE-APACHE and THIRD-PARTY-NOTICES.md (when present). `<archive>.sha256` holds
"<hex>  <archive file name>", the format `sha256sum -c` reads.

Usage: python3 -I scripts/package-release.py --name clifexp --version 1.0.0 --target x86_64-unknown-linux-musl \
           --out dist BINARY...
"""
import argparse, hashlib, os, shutil, sys, tarfile, tempfile, zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOCS = ("README.md", "LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.md")


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--name", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("binaries", nargs="+")
    args = parser.parse_args()

    stem = f"{args.name}-{args.version}-{args.target}"
    windows = "windows" in args.target
    os.makedirs(args.out, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        folder = os.path.join(tmp, stem)
        os.mkdir(folder)
        for binary in args.binaries:
            if not os.path.isfile(binary):
                print(f"missing binary {binary}", file=sys.stderr)
                return 1
            shutil.copy2(binary, folder)
        for doc in DOCS:
            source = os.path.join(ROOT, doc)
            if os.path.exists(source):
                shutil.copy2(source, folder)
            elif doc != "THIRD-PARTY-NOTICES.md":
                print(f"missing {doc}", file=sys.stderr)
                return 1
        if windows:
            archive = os.path.join(args.out, f"{stem}.zip")
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
                for name in sorted(os.listdir(folder)):
                    zf.write(os.path.join(folder, name), f"{stem}/{name}")
        else:
            archive = os.path.join(args.out, f"{stem}.tar.gz")
            with tarfile.open(archive, "w:gz") as tf:
                for name in sorted(os.listdir(folder)):
                    path = os.path.join(folder, name)
                    info = tf.gettarinfo(path, f"{stem}/{name}")
                    info.uid = info.gid = 0
                    info.uname = info.gname = ""
                    if name in {os.path.basename(b) for b in args.binaries}:
                        info.mode = 0o755
                    with open(path, "rb") as f:
                        tf.addfile(info, f)
    with open(f"{archive}.sha256", "w", newline="\n") as f:
        f.write(f"{sha256(archive)}  {os.path.basename(archive)}\n")
    print(archive)
    return 0


if __name__ == "__main__":
    sys.exit(main())
