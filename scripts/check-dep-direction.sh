#!/usr/bin/env bash
# Enforces the crate dependency direction of adr/0002 + adr/0020 / specs/architecture.md §1:
#   - the UI-agnostic crates never depend (even transitively) on a UI stack (ratatui, crossterm, egui, eframe);
#   - clifexp-platform depends on no other workspace crate;
#   - clifexp-engine and clifexp-render depend on no workspace crate except clifexp-platform;
#   - clifexp-core depends on no frontend crate (clifexp, clifexp-tui);
#   - the desktop frontend (clifexp) never pulls in the terminal stack, and clifexp-tui never pulls in the desktop stack.
# Checked for every target platform, with all features. Usage: scripts/check-dep-direction.sh
set -euo pipefail

fail=0

# Normal (non-dev, non-build) dependencies of a workspace crate, as bare crate names, excluding the crate itself.
deps_of() {
    cargo tree --locked -p "$1" -e normal --target all --all-features --prefix none --format '{p}' --no-dedupe \
        | awk '{print $1}' | sort -u | grep -vx "$1" || true
}

check_forbidden() {
    local crate=$1 pattern=$2 reason=$3 hits
    hits=$(deps_of "$crate" | grep -E "$pattern" || true)
    if [[ -n "$hits" ]]; then
        echo "error: $crate must not depend on $reason, but its dependency tree contains:" >&2
        echo "$hits" | sed 's/^/  - /' >&2
        fail=1
    fi
}

ui_stack='^(ratatui|ratatui-.*|crossterm|egui|egui-.*|egui_.*|eframe|epaint|winit)$'
for crate in clifexp-platform clifexp-engine clifexp-render clifexp-core; do
    check_forbidden "$crate" "$ui_stack" "a UI stack (adr/0002, adr/0020)"
done
check_forbidden clifexp-platform '^clifexp' "other workspace crates (adr/0002)"
check_forbidden clifexp-engine '^clifexp-(engine|render|remote|core|tui)$|^clifexp$' "workspace crates other than clifexp-platform (adr/0002)"
check_forbidden clifexp-render '^clifexp-(engine|render|remote|core|tui)$|^clifexp$' "workspace crates other than clifexp-platform (adr/0002)"
check_forbidden clifexp-core '^clifexp-tui$|^clifexp$' "a frontend crate (adr/0020)"
check_forbidden clifexp '^(ratatui|ratatui-.*|crossterm)$' "the terminal UI stack, which belongs to clifexp-tui (adr/0020)"
check_forbidden clifexp-tui '^(egui|egui-.*|egui_.*|eframe|epaint|winit)$' "the desktop UI stack, which belongs to clifexp (adr/0020)"

if [[ $fail -eq 0 ]]; then
    echo "dependency direction ok (adr/0002, adr/0020)"
fi
exit $fail
