#!/usr/bin/env python3
"""Runs the clifexp-tui smoke checklist (specs/quality-and-nfr.md §2, T062) in a private tmux server and checks the screen.

Steps: launch, navigate a 10,000-entry folder (G, gg), filter, cp/mv/rm round-trip, open Markdown, HTML, PDF and code tabs,
the image modal with n/p, resize the terminal, quit with exit code 0. The panic-restore check is
scripts/check-terminal-restore.py. Everything runs in a temporary folder with a default config; `rm -f` deletes only the
file the script created there. Needs tmux (Linux, macOS).

With --clean-env the binary gets only PATH, TERM, HOME and the --env values, like a headless server session (no
DISPLAY, Wayland, locale or XDG variables).

Usage: python3 -I scripts/smoke-tui.py BINARY [--term xterm-256color] [--env NAME=VALUE ...] [--size 120x40] [--clean-env]
       [--keep]
"""
import argparse, os, shlex, shutil, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIXTURES = os.path.join(ROOT, "tests", "fixtures")
SOCKET = f"clifexp-smoke-{os.getpid()}"


class Tmux:
    def __init__(self):
        self.base = ["tmux", "-L", SOCKET, "-f", os.devnull]

    def run(self, *args, check=True):
        return subprocess.run(self.base + list(args), check=check, capture_output=True, text=True)

    def screen(self):
        return self.run("capture-pane", "-p", "-t", "smoke", check=False).stdout

    def keys(self, *keys):
        self.run("send-keys", "-t", "smoke", *keys)

    def text(self, text):
        self.run("send-keys", "-t", "smoke", "-l", text)

    def kill(self):
        self.run("kill-server", check=False)


def prepare(root):
    big = os.path.join(root, "big")
    os.mkdir(big)
    for i in range(10_000):
        open(os.path.join(big, f"file_{i:05d}.txt"), "w").close()
    work = os.path.join(root, "work")
    os.mkdir(work)
    for name in ("docs/README.md", "docs/page.html", "docs/sample.pdf", "docs/main.rs", "images/sample.png",
                 "images/sample.jpg"):
        shutil.copy(os.path.join(FIXTURES, name), work)
    return work


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("--term", default="xterm-256color")
    parser.add_argument("--env", action="append", default=[])
    parser.add_argument("--size", default="120x40")
    parser.add_argument("--clean-env", action="store_true")
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    width, height = (int(v) for v in args.size.split("x"))
    binary = os.path.abspath(args.binary)

    root = tempfile.mkdtemp(prefix="clifexp-smoke-")
    work = prepare(root)
    config = os.path.join(root, "config.toml")
    with open(config, "wb") as f:
        f.write(subprocess.run([binary, "--print-default-config"], check=True, capture_output=True).stdout)
    status = os.path.join(root, "exit-status")
    env = ["env"] + (["-i", "PATH=/usr/bin:/bin"] if args.clean_env else []) + [f"TERM={args.term}", "BROWSER=true", f"HOME={root}"] + args.env
    command = " ".join(shlex.quote(part) for part in env + [binary, "--config", config, work])
    tmux = Tmux()
    tmux.run("new-session", "-d", "-x", str(width), "-y", str(height), "-s", "smoke",
             f"{command}; echo $? > {shlex.quote(status)}; sleep 30")
    results = []

    def wait_for(label, *needles, timeout=8.0, absent=()):
        deadline = time.monotonic() + timeout
        screen = ""
        while time.monotonic() < deadline:
            screen = tmux.screen()
            if all(n in screen for n in needles) and not any(a in screen for a in absent):
                results.append((label, True, ""))
                return True
            time.sleep(0.1)
        missing = [n for n in needles if n not in screen] + [f"not {a}" for a in absent if a in screen]
        results.append((label, False, f"missing {missing}\n{screen}"))
        return False

    def command_line(text):
        tmux.keys(":")
        tmux.text(text)
        tmux.keys("Enter")

    try:
        wait_for("launch", "README.md", "sample.png")
        command_line("cd ../big")
        wait_for("navigate 10k: open", "file_00000.txt")
        tmux.keys("G")
        wait_for("navigate 10k: G", "file_09999.txt")
        tmux.text("gg")
        wait_for("navigate 10k: gg", "file_00000.txt", absent=("file_09999.txt",))
        tmux.keys("/")
        tmux.text("file_0999")
        wait_for("filter", "file_09990.txt", absent=("file_00000.txt",))
        tmux.keys("Escape", "Escape")
        command_line("cd ../work")
        wait_for("back to work", "README.md")

        command_line("cp main.rs copy.rs")
        wait_for("cp", "copy.rs")
        ok = os.path.exists(os.path.join(work, "copy.rs"))
        results.append(("cp on disk", ok, "" if ok else "copy.rs missing"))
        command_line("mv copy.rs moved.rs")
        wait_for("mv", "moved.rs", absent=("copy.rs",))
        command_line("rm -f moved.rs")
        wait_for("rm -f", "README.md", absent=("moved.rs",))
        ok = sorted(os.listdir(work)) == ["README.md", "main.rs", "page.html", "sample.jpg", "sample.pdf", "sample.png"]
        results.append(("cp/mv/rm round-trip on disk", ok, "" if ok else str(sorted(os.listdir(work)))))

        for name, needle in (("README.md", "Sample Document"), ("page.html", "Sample Page"), ("sample.pdf", "Sample PDF - Page 1"),
                             ("main.rs", "fn main")):
            command_line(f"open {name}")
            wait_for(f"open {name}", needle)
            if name == "sample.pdf":
                tmux.keys("v")
                wait_for("sample.pdf page view", "Page 1/3", "Fit Page", "halfblocks")
                tmux.keys("]")
                wait_for("sample.pdf page next", "Page 2/3")
                tmux.keys("+")
                wait_for("sample.pdf page zoom in", "%", absent=("Fit Page",))
                tmux.keys("j")
                tmux.keys("R")
                wait_for("sample.pdf page rotate", "90")
                tmux.keys("0")
                wait_for("sample.pdf page fit", "Fit Page")
                tmux.keys("v")
                wait_for("sample.pdf back to text", "Page 2")
            command_line("q")
            wait_for(f"close {name}", "sample.png", "page.html")

        command_line("open sample.png")
        wait_for("image modal", "sample.png (2/2)")
        tmux.keys("n")
        wait_for("image modal n (wraps)", "sample.jpg (1/2)")
        tmux.keys("p")
        wait_for("image modal p", "sample.png (2/2)")
        tmux.keys("Escape")
        wait_for("image modal close", "README.md", "main.rs")

        tmux.run("resize-window", "-t", "smoke", "-x", "80", "-y", "24")
        wait_for("resize 80x24", "README.md")
        tmux.run("resize-window", "-t", "smoke", "-x", str(width), "-y", str(height))
        wait_for("resize back", "README.md", "sample.png")

        command_line("q")
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline and not os.path.exists(status):
            time.sleep(0.1)
        code = open(status).read().strip() if os.path.exists(status) else "none"
        results.append(("quit with exit code 0", code == "0", f"exit status {code}"))
    finally:
        tmux.kill()
        if not args.keep:
            shutil.rmtree(root, ignore_errors=True)

    failed = [r for r in results if not r[1]]
    for label, ok, detail in results:
        print(f"{'PASS' if ok else 'FAIL'}  {label}")
        if not ok:
            print("      " + detail.replace("\n", "\n      "))
    clean = " clean env" if args.clean_env else ""
    print(f"{len(results) - len(failed)}/{len(results)} passed (TERM={args.term} {' '.join(args.env)}{clean})")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
