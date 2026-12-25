#!/usr/bin/env python3
"""Checks criterion results against the NFR-2 budgets (specs/quality-and-nfr.md §1, T060).

Reads every target/criterion/**/new/sample.json, takes the p95 of the per-iteration times and fails when
- bench_list_10k + bench_render_explorer is 50 ms or more,
- a 200x60 frame bench (bench_render_explorer, ascii_*200x60*) is 4 ms or more,
- with --baseline FILE, a bench's p95 is more than 20% over the p95 stored in FILE.
--save FILE writes the current p95 values (nanoseconds, by bench id) for a later --baseline run.

Usage: python3 -I scripts/check-bench-budgets.py [--criterion DIR] [--baseline FILE] [--save FILE]
"""
import argparse, json, math, os, sys

LIST_SUM_BENCHES = ("bench_list_10k", "bench_render_explorer")
LIST_SUM_BUDGET_MS = 50.0
FRAME_BUDGET_MS = 4.0
REGRESSION_LIMIT = 0.20


def is_frame_bench(bench_id):
    return bench_id == "bench_render_explorer" or (bench_id.startswith("ascii_") and "200x60" in bench_id)


def p95(values):
    ordered = sorted(values)
    rank = max(1, math.ceil(0.95 * len(ordered)))
    return ordered[rank - 1]


def load_results(root):
    results = {}
    for dirpath, _dirs, files in os.walk(root):
        if os.path.basename(dirpath) != "new" or "sample.json" not in files or "benchmark.json" not in files:
            continue
        with open(os.path.join(dirpath, "benchmark.json")) as f:
            bench_id = json.load(f)["full_id"]
        with open(os.path.join(dirpath, "sample.json")) as f:
            sample = json.load(f)
        per_iter = [t / n for t, n in zip(sample["times"], sample["iters"]) if n > 0]
        if per_iter:
            results[bench_id] = p95(per_iter)
    return results


def ms(ns):
    return ns / 1e6


def check(results, baseline):
    failures = []
    if all(b in results for b in LIST_SUM_BENCHES):
        total = ms(sum(results[b] for b in LIST_SUM_BENCHES))
        print(f"list 10k + render explorer p95: {total:.3f} ms (budget < {LIST_SUM_BUDGET_MS:.0f} ms)")
        if total >= LIST_SUM_BUDGET_MS:
            failures.append(f"list 10k + render explorer p95 {total:.3f} ms >= {LIST_SUM_BUDGET_MS:.0f} ms")
    else:
        missing = ", ".join(b for b in LIST_SUM_BENCHES if b not in results)
        failures.append(f"missing results for {missing}")

    width = max((len(b) for b in results), default=10)
    for bench_id in sorted(results):
        now = results[bench_id]
        line = f"  {bench_id:<{width}}  p95 {ms(now):10.3f} ms"
        if is_frame_bench(bench_id):
            line += f"  frame budget < {FRAME_BUDGET_MS:.0f} ms"
            if ms(now) >= FRAME_BUDGET_MS:
                failures.append(f"{bench_id} p95 {ms(now):.3f} ms >= {FRAME_BUDGET_MS:.0f} ms")
        if baseline and bench_id in baseline and baseline[bench_id] > 0:
            change = now / baseline[bench_id] - 1.0
            line += f"  {change:+.1%} vs baseline"
            if change > REGRESSION_LIMIT:
                failures.append(f"{bench_id} p95 {change:+.1%} over the baseline (limit +{REGRESSION_LIMIT:.0%})")
        print(line)
    return failures


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--criterion", default=os.path.join("target", "criterion"))
    parser.add_argument("--baseline")
    parser.add_argument("--save")
    args = parser.parse_args()

    results = load_results(args.criterion)
    if not results:
        print(f"no criterion results under {args.criterion}", file=sys.stderr)
        return 2

    baseline = None
    if args.baseline and os.path.exists(args.baseline):
        with open(args.baseline) as f:
            baseline = json.load(f)
    elif args.baseline:
        print(f"no baseline at {args.baseline}: checking the absolute budgets only")

    failures = check(results, baseline)
    if args.save:
        with open(args.save, "w") as f:
            json.dump(results, f, indent=2, sort_keys=True)
            f.write("\n")
    for failure in failures:
        print(f"FAIL: {failure}", file=sys.stderr)
    print("ALL BUDGETS MET" if not failures else f"{len(failures)} budget failure(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
