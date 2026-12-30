#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

usage() {
    cat <<'EOF'
Usage: ./dev.sh <command> [target] [options] [-- <args>...]

Commands:
  dev, start   Build and run clifexp (default) or clifexp-tui
  compile      Fast type-check (cargo check) for gui, tui, or all (default)
  build        Compile binary for gui, tui, or all (default)
  test         Run cargo test for gui, tui, or all (default: workspace)
  lint         Run fmt check, clippy (-D warnings), dep-direction, and link checks
  package      Build release binary and package archive + SHA256 into dist/
  clean        Clean workspace crate build artifacts (keeps external dep cache)
  help         Show this help message

Targets:
  gui, desktop, clifexp        Desktop GUI binary (clifexp)
  tui, clifexp-tui             Terminal companion binary (clifexp-tui)
  all                          Both binaries / full workspace

Options:
  --release                    Use release profile (dev/start, compile, build)
  --target <triple>            Rust target triple (build, package)
  --out <dir>                  Output directory for package (default: dist)

Examples:
  ./dev.sh dev
  ./dev.sh dev tui -- /tmp
  ./dev.sh start gui --release -- ~
  ./dev.sh compile all
  ./dev.sh build gui --release
  ./dev.sh test
  ./dev.sh test gui -- os::wallpaper
  ./dev.sh package all
  ./dev.sh package tui --target x86_64-unknown-linux-musl
EOF
}

resolve_target() {
    case "${1:-}" in
        gui|desktop|clifexp)
            printf 'clifexp'
            ;;
        tui|clifexp-tui)
            printf 'clifexp-tui'
            ;;
        all)
            printf 'all'
            ;;
        *)
            return 1
            ;;
    esac
}

workspace_version() {
    awk -F'"' '/^version = "/ { print $2; exit }' "$ROOT_DIR/Cargo.toml"
}

host_triple() {
    rustc -vV | awk '/^host: / { print $2; exit }'
}

binary_path() {
    local name="$1"
    local profile="$2"
    local triple="${3:-}"
    local ext=""
    if [[ "$triple" == *windows* ]]; then
        ext=".exe"
    fi
    if [[ -n "$triple" ]]; then
        printf '%s/target/%s/%s/%s%s' "$ROOT_DIR" "$triple" "$profile" "$name" "$ext"
    else
        printf '%s/target/%s/%s%s' "$ROOT_DIR" "$profile" "$name" "$ext"
    fi
}

cmd_compile() {
    local target="all"
    local release=0
    local -a extra=()

    if [[ $# -gt 0 ]] && resolved="$(resolve_target "$1")"; then
        target="$resolved"
        shift
    fi
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --release) release=1 ;;
            --) shift; extra+=("$@"); break ;;
            *) extra+=("$1") ;;
        esac
        shift
    done

    local -a args=(check --all-targets)
    if [[ "$target" == "all" ]]; then
        args+=(--workspace)
    else
        args+=(-p "$target")
    fi
    if [[ $release -eq 1 ]]; then
        args+=(--release)
    fi
    exec cargo "${args[@]}" "${extra[@]}"
}

cmd_build() {
    local target="all"
    local release=0
    local triple=""
    local -a extra=()

    if [[ $# -gt 0 ]] && resolved="$(resolve_target "$1")"; then
        target="$resolved"
        shift
    fi
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --release) release=1 ;;
            --target) triple="${2:?--target requires a value}"; shift ;;
            --) shift; extra+=("$@"); break ;;
            *) extra+=("$1") ;;
        esac
        shift
    done

    local -a args=(build)
    if [[ "$target" == "all" ]]; then
        args+=(-p clifexp -p clifexp-tui)
    else
        args+=(-p "$target")
    fi
    if [[ $release -eq 1 ]]; then
        args+=(--release)
    fi
    if [[ -n "$triple" ]]; then
        args+=(--target "$triple")
    fi
    exec cargo "${args[@]}" "${extra[@]}"
}

cmd_start() {
    local target="clifexp"
    local release=0
    local -a app_args=()

    if [[ $# -gt 0 ]] && resolved="$(resolve_target "$1")"; then
        if [[ "$resolved" == "all" ]]; then
            printf 'error: start/dev requires a single target: gui (clifexp) or tui (clifexp-tui)\n' >&2
            exit 2
        fi
        target="$resolved"
        shift
    fi
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --release) release=1 ;;
            --) shift; app_args+=("$@"); break ;;
            *) app_args+=("$1") ;;
        esac
        shift
    done

    local -a cargo_args=(run -p "$target" --bin "$target")
    if [[ $release -eq 1 ]]; then
        cargo_args+=(--release)
    fi
    if [[ ${#app_args[@]} -gt 0 ]]; then
        exec cargo "${cargo_args[@]}" -- "${app_args[@]}"
    else
        exec cargo "${cargo_args[@]}"
    fi
}

cmd_test() {
    local target="all"
    local -a extra=()

    if [[ $# -gt 0 ]] && resolved="$(resolve_target "$1")"; then
        target="$resolved"
        shift
    fi
    if [[ "${1:-}" == "--" ]]; then
        shift
    fi
    extra=("$@")

    local -a args=(test)
    if [[ "$target" == "all" ]]; then
        args+=(--workspace)
    else
        args+=(-p "$target")
    fi
    exec cargo "${args[@]}" "${extra[@]}"
}

cmd_lint() {
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    "$ROOT_DIR/scripts/check-dep-direction.sh"
    python3 "$ROOT_DIR/scripts/check-links.py"
}

cmd_package() {
    local target="all"
    local triple=""
    local out_dir="$ROOT_DIR/dist"

    if [[ $# -gt 0 ]] && resolved="$(resolve_target "$1")"; then
        target="$resolved"
        shift
    fi
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --target) triple="${2:?--target requires a value}"; shift ;;
            --out) out_dir="${2:?--out requires a value}"; shift ;;
            *)
                printf 'error: unknown package option: %s\n' "$1" >&2
                exit 2
                ;;
        esac
        shift
    done

    local version
    version="$(workspace_version)"
    local effective_triple="${triple:-$(host_triple)}"

    local -a bins=()
    local pkg_name=""
    if [[ "$target" == "all" ]]; then
        bins=(clifexp clifexp-tui)
        pkg_name="clifexp"
    else
        bins=("$target")
        pkg_name="$target"
    fi

    local -a build_args=(build --release)
    for b in "${bins[@]}"; do
        build_args+=(-p "$b")
    done
    if [[ -n "$triple" ]]; then
        build_args+=(--target "$triple")
    fi
    cargo "${build_args[@]}"

    local -a bin_paths=()
    for b in "${bins[@]}"; do
        bin_paths+=("$(binary_path "$b" release "$triple")")
    done

    python3 -I "$ROOT_DIR/scripts/package-release.py" \
        --name "$pkg_name" \
        --version "$version" \
        --target "$effective_triple" \
        --out "$out_dir" \
        "${bin_paths[@]}"
}

cmd_clean() {
    exec cargo clean \
        -p clifexp \
        -p clifexp-tui \
        -p clifexp-core \
        -p clifexp-engine \
        -p clifexp-platform \
        -p clifexp-render
}

main() {
    if [[ $# -eq 0 ]]; then
        usage
        exit 0
    fi

    local cmd="$1"
    shift
    case "$cmd" in
        dev|start) cmd_start "$@" ;;
        compile|check) cmd_compile "$@" ;;
        build) cmd_build "$@" ;;
        test) cmd_test "$@" ;;
        lint|gate) cmd_lint "$@" ;;
        package|pkg) cmd_package "$@" ;;
        clean) cmd_clean "$@" ;;
        help|-h|--help) usage ;;
        *)
            printf 'error: unknown command: %s\n\n' "$cmd" >&2
            usage >&2
            exit 2
            ;;
    esac
}

main "$@"
