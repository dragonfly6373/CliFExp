#!/usr/bin/env python3
"""Checks that clifexp-tui restores the terminal (NFR-3, architecture.md §4) after a normal quit, the panic test
hook, SIGTERM/SIGHUP/SIGINT and a real hang-up, with and without kitty keyboard protocol support (T010).

Runs the binary on a pseudo-terminal as session leader with a controlling tty, answers the keyboard
protocol query like a terminal would, and compares the pty's termios after exit with its state before launch.
Linux and macOS only (pty). Needs a debug build, because the panic hook is debug-only.

Usage: python3 -I scripts/check-terminal-restore.py target/debug/clifexp-tui
"""
import fcntl, os, select, signal, struct, subprocess, sys, termios, time

BIN = sys.argv[1]
QUERY = b"\x1b[?u\x1b[c"


def run(name, kitty, action, env_extra=None):
    master, slave = os.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    before = termios.tcgetattr(slave)

    def ctty():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    env = dict(os.environ, **(env_extra or {}))
    t0 = time.monotonic()
    p = subprocess.Popen([BIN, "/tmp"], stdin=slave, stdout=slave, stderr=slave,
                         preexec_fn=ctty, env=env, close_fds=True)
    out = bytearray()
    answered = False
    first_frame = None

    def pump(timeout):
        nonlocal answered, first_frame
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            r, _, _ = select.select([master], [], [], 0.02)
            if r:
                try:
                    chunk = os.read(master, 65536)
                except OSError:
                    return
                out.extend(chunk)
                if not answered and QUERY in out:
                    answered = True
                    os.write(master, (b"\x1b[?0u" if kitty else b"") + b"\x1b[?62;22c")
                if first_frame is None and b"quit" in out:
                    first_frame = time.monotonic() - t0
            elif p.poll() is not None:
                return

    pump(1.5)
    action(p, master)
    try:
        code = p.wait(timeout=3)
    except subprocess.TimeoutExpired:
        p.kill(); code = "HUNG"
    pump(0.3)
    after = termios.tcgetattr(slave)
    os.close(master); os.close(slave)
    return dict(name=name, code=code, out=bytes(out), before=before, after=after, first_frame=first_frame)


def last(out, seq):
    return out.rfind(seq)


def report(r, kitty, expect_code, expect_msg=None):
    out = r["out"]
    lflag_ok = r["after"] == r["before"]
    echo = bool(r["after"][3] & termios.ECHO); icanon = bool(r["after"][3] & termios.ICANON)
    seqs = {"pop-kbd": b"\x1b[<1u", "show-cursor": b"\x1b[?25h", "paste-off": b"\x1b[?2004l", "leave-alt": b"\x1b[?1049l"}
    # The restore block ends at the last leave-alt; ratatui's Terminal drop may print a harmless
    # show-cursor after it while unwinding from a panic.
    alt = last(out, seqs["leave-alt"])
    pos = {k: (out.rfind(v, 0, alt) if k != "leave-alt" else alt) for k, v in seqs.items()}
    pushed = b"\x1b[>1u" in out
    order = [k for k in ("pop-kbd", "show-cursor", "paste-off", "leave-alt") if pos[k] >= 0]
    in_order = sorted(order, key=lambda k: pos[k]) == order
    checks = {
        "exit code": r["code"] == expect_code,
        "termios identical to before launch": lflag_ok,
        "echo+icanon on": echo and icanon,
        "kbd flags pushed iff supported": pushed == kitty,
        "kbd flags popped iff pushed": (pos["pop-kbd"] >= 0) == pushed,
        "cursor shown, paste off, main screen": all(pos[k] >= 0 for k in ("show-cursor", "paste-off", "leave-alt")),
        "restore order kbd→cursor→paste→alt": in_order,
    }
    if expect_msg is not None:
        m = out.find(expect_msg)
        checks["panic message after leave-alt"] = m > pos["leave-alt"] >= 0
    ok = all(checks.values())
    ff = f'{r["first_frame"]*1000:.0f} ms' if r["first_frame"] else "n/a"
    print(f'{"PASS" if ok else "FAIL"}  {r["name"]:<38} exit={r["code"]!s:<4} first-frame={ff}')
    for k, v in checks.items():
        if not v:
            print(f"      ✗ {k}")
    return ok


def key(b):
    return lambda p, m: (os.write(m, b), None)


def sig(s):
    return lambda p, m: p.send_signal(s)


def ctrl_c_then_q(p, m):
    os.write(m, b"\x03"); time.sleep(0.5)
    assert p.poll() is None, "Ctrl+C must not quit"
    os.write(m, b"q")


def resize_then_q(p, m):
    fcntl.ioctl(m, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    time.sleep(0.4); os.write(m, b"q")


results = []
for kitty in (True, False):
    tag = "kitty" if kitty else "no-kitty"
    results.append(report(run(f"q quits ({tag})", kitty, key(b"q")), kitty, 0))
    results.append(report(run(f"panic ({tag})", kitty, lambda p, m: None, {"CLIFEXP_TEST_PANIC": "1"}), kitty, 101,
                          b"CLIFEXP_TEST_PANIC=1: forced panic"))
    results.append(report(run(f"SIGTERM ({tag})", kitty, sig(signal.SIGTERM)), kitty, 0))
results.append(report(run("SIGHUP via kill", True, sig(signal.SIGHUP)), True, 0))
results.append(report(run("SIGINT via kill", True, sig(signal.SIGINT)), True, 0))
results.append(report(run("Ctrl+C key does not quit, then q", True, ctrl_c_then_q), True, 0))
results.append(report(run("resize, then q", True, resize_then_q), True, 0))

# Hang-up: the terminal goes away (master closed). Only checks that the process ends promptly.
master, slave = os.openpty()
p = subprocess.Popen([BIN], stdin=slave, stdout=slave, stderr=slave,
                     preexec_fn=lambda: (os.setsid(), fcntl.ioctl(0, termios.TIOCSCTTY, 0)), close_fds=True)
os.close(slave); time.sleep(2.5); os.close(master)
try:
    code = p.wait(timeout=3); print(f"PASS  {'master closed (real hang-up)':<38} exit={code} (process ended)")
except subprocess.TimeoutExpired:
    p.kill(); print("FAIL  master closed: process hung"); results.append(False)

print("ALL PASS" if all(results) else "SOME FAILED")
sys.exit(0 if all(results) else 1)
