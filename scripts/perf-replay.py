#!/usr/bin/env python3
"""Replays tests/fixtures/perf/replay-10k.keys in clifexp-tui against a 10,000-entry folder and checks the input-latency
budget (NFR-2: key -> frame flushed < 16 ms p99, specs/quality-and-nfr.md §1, T061).

Needs a build with the perf-hud feature. Runs the binary on a 200x60 pseudo-terminal with the image protocol forced to
halfblocks (no query timeout), a default config and a temporary 10k folder, then reads the CSV the binary writes on exit.
Linux and macOS only (pty).

Usage: cargo build --release -p clifexp-tui --features perf-hud
       python3 -I scripts/perf-replay.py target/release/clifexp-tui [--keys FILE] [--interval-ms 20] [--runs 3]
"""
import argparse, csv, fcntl, os, select, shutil, struct, subprocess, sys, tempfile, termios, time

BUDGET_US = 16_000
QUERY = b"\x1b[?u\x1b[c"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_KEYS = os.path.join(ROOT, "tests", "fixtures", "perf", "replay-10k.keys")
SAMPLE_PDF = os.path.join(ROOT, "tests", "fixtures", "docs", "sample.pdf")


def make_dir(root, count):
    folder = os.path.join(root, "dir10k")
    os.mkdir(folder)
    for i in range(count):
        open(os.path.join(folder, f"file_{i:05d}.txt"), "w").close()
    if os.path.exists(SAMPLE_PDF):
        shutil.copy(SAMPLE_PDF, os.path.join(folder, "sample.pdf"))
    return folder


def run_once(binary, folder, config, keys, interval, csv_path):
    master, slave = os.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 60, 200, 0, 0))

    def ctty():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    env = dict(os.environ, BROWSER="true", TERM="xterm-256color", CLIFEXP_IMAGE_PROTOCOL="halfblocks",
               CLIFEXP_PERF_CSV=csv_path)
    argv = [binary, "--config", config, "--replay", keys, "--replay-interval-ms", str(interval), folder]
    proc = subprocess.Popen(argv, stdin=slave, stdout=slave, stderr=slave, preexec_fn=ctty, env=env, close_fds=True)
    out = bytearray()
    answered = False
    deadline = time.monotonic() + 180
    while time.monotonic() < deadline:
        ready, _, _ = select.select([master], [], [], 0.05)
        if ready:
            try:
                out.extend(os.read(master, 65536))
            except OSError:
                break
            if not answered and QUERY in out:
                answered = True
                os.write(master, b"\x1b[?62;22c")
        elif proc.poll() is not None:
            break
    if proc.poll() is None:
        proc.kill()
        proc.wait()
        os.close(master)
        os.close(slave)
        raise SystemExit("replay did not finish in 180 s")
    os.close(master)
    os.close(slave)
    if proc.returncode != 0:
        raise SystemExit(f"clifexp-tui exited with {proc.returncode}")
    with open(csv_path) as f:
        return [int(row["latency_us"]) for row in csv.DictReader(f)]


def percentile(sorted_values, percent):
    rank = max(1, -(-len(sorted_values) * percent // 100))
    return sorted_values[min(rank, len(sorted_values)) - 1]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("--keys", default=DEFAULT_KEYS)
    parser.add_argument("--interval-ms", type=int, default=20)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()

    worst = 0
    with tempfile.TemporaryDirectory(prefix="clifexp-replay-") as root:
        folder = make_dir(root, 10_000)
        config = os.path.join(root, "config.toml")
        with open(config, "wb") as f:
            f.write(subprocess.run([args.binary, "--print-default-config"], check=True, capture_output=True).stdout)
        for run in range(1, args.runs + 1):
            latencies = sorted(run_once(args.binary, folder, config, os.path.abspath(args.keys), args.interval_ms,
                                        os.path.join(root, f"run{run}.csv")))
            if not latencies:
                raise SystemExit("no key latencies recorded")
            p50, p99 = percentile(latencies, 50), percentile(latencies, 99)
            worst = max(worst, p99)
            print(f"run {run}: keys {len(latencies)}  p50 {p50 / 1000:.1f} ms  p99 {p99 / 1000:.1f} ms  "
                  f"max {latencies[-1] / 1000:.1f} ms")
    if worst >= BUDGET_US:
        print(f"FAIL: p99 {worst / 1000:.1f} ms >= {BUDGET_US / 1000:.0f} ms", file=sys.stderr)
        return 1
    print(f"input latency budget met (p99 < {BUDGET_US / 1000:.0f} ms)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
