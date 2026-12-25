#!/usr/bin/env bash
# Verifies that release binaries need no dynamic library outside the OS (adr/0011, adr/0019, NFR-4; T005, promoted in T063).
#   ELF (Linux musl): no PT_INTERP program header and no dynamic section.
#   ELF with --gui (the desktop binary on Linux glibc, adr/0020): only glibc-family libraries are NEEDED; the GUI libraries
#     (X11, Wayland, OpenGL) are loaded at run time.
#   PE (Windows MSVC): every imported DLL is an OS DLL, and no CRT DLL (vcruntime/ucrtbase/msvcp/api-ms-win-crt).
#   Mach-O (macOS): every linked dylib lives under /usr/lib or /System (needs otool or llvm-otool).
#   --max-mb N: also fails a binary of N MiB or more (quality-and-nfr.md §4: 15 MB for clifexp-tui).
# Usage: check-static.sh [--gui] [--max-mb N] <binary>...   Needs readelf (binutils) and llvm-readobj (rustup llvm-tools).
set -euo pipefail

gui=0
max_mb=0
while (($#)); do
    case "$1" in
        --gui) gui=1; shift ;;
        --max-mb) max_mb=$2; shift 2 ;;
        --) shift; break ;;
        -*) echo "unknown option $1" >&2; exit 2 ;;
        *) break ;;
    esac
done
(($#)) || { echo "usage: check-static.sh [--gui] [--max-mb N] <binary>..." >&2; exit 2; }

readobj=${LLVM_READOBJ:-$(command -v llvm-readobj || true)}
if [[ -z "$readobj" ]]; then
    readobj=$(find "$(rustc --print sysroot)/lib/rustlib" -name llvm-readobj -type f 2>/dev/null | head -1 || true)
fi

# OS DLLs that are always present on Windows 10+. Anything else is a redistributable and fails.
win_os_dlls='^(advapi32|bcrypt|bcryptprimitives|combase|crypt32|dwmapi|gdi32|imm32|kernel32|ntdll|ole32|oleaut32|opengl32|propsys|secur32|shell32|shlwapi|user32|userenv|uxtheme|version|winmm|ws2_32|api-ms-win-core-[a-z0-9-]+)\.dll$'
win_crt_dlls='^(vcruntime[0-9_]*|msvcp[0-9_]*|ucrtbase|api-ms-win-crt-[a-z0-9-]+)\.dll$'
glibc_libs='^(libc\.so\.6|libm\.so\.6|libgcc_s\.so\.1|libdl\.so\.2|libpthread\.so\.0|librt\.so\.1|ld-linux-(x86-64|aarch64)\.so\.[12])$'

size_mib() {
    local bytes
    bytes=$(wc -c <"$1")
    echo $(((bytes + 1048575) / 1048576))
}

fail=0
for bin in "$@"; do
    kind=$(file -b "$bin")
    case "$kind" in
        ELF*)
            needed=$(readelf -dW "$bin" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
            if ((gui)); then
                bad=$(grep -vE "$glibc_libs" <<<"$needed" || true)
                if [[ -n "$bad" ]]; then
                    echo "FAIL $bin: non-glibc libraries: $(tr '\n' ' ' <<<"$bad")"; fail=1
                else
                    echo "ok   $bin: glibc only ($(tr '\n' ' ' <<<"$needed")) ($(du -h "$bin" | cut -f1))"
                fi
            elif readelf -lW "$bin" | grep -q 'INTERP' || [[ -n "$needed" ]]; then
                echo "FAIL $bin: dynamically linked: $(tr '\n' ' ' <<<"$needed")"; fail=1
            else
                echo "ok   $bin: static ELF ($(du -h "$bin" | cut -f1))"
            fi
            ;;
        PE32*)
            [[ -n "$readobj" ]] || { echo "FAIL $bin: llvm-readobj not found (rustup component add llvm-tools)"; fail=1; continue; }
            mapfile -t dlls < <("$readobj" --coff-imports "$bin" | sed -n 's/^ *Name: \(.*\.dll\)$/\1/Ip' | tr 'A-Z' 'a-z' | sort -u)
            bad=()
            for dll in "${dlls[@]}"; do
                if [[ $dll =~ $win_crt_dlls ]] || ! [[ $dll =~ $win_os_dlls ]]; then bad+=("$dll"); fi
            done
            if ((${#bad[@]})); then
                echo "FAIL $bin: non-OS or CRT DLLs: ${bad[*]}"; fail=1
            else
                echo "ok   $bin: OS DLLs only (${dlls[*]}) ($(du -h "$bin" | cut -f1))"
            fi
            ;;
        Mach-O*)
            otool=$(command -v otool || command -v llvm-otool || true)
            [[ -n "$otool" ]] || { echo "FAIL $bin: otool not found"; fail=1; continue; }
            bad=$("$otool" -L "$bin" | tail -n +2 | awk '{print $1}' | grep -vE '^(/usr/lib/|/System/)' || true)
            if [[ -n "$bad" ]]; then
                echo "FAIL $bin: non-system dylibs: $bad"; fail=1
            else
                echo "ok   $bin: system dylibs only ($(du -h "$bin" | cut -f1))"
            fi
            ;;
        *) echo "FAIL $bin: unknown binary format: $kind"; fail=1; continue ;;
    esac
    if ((max_mb)) && (($(size_mib "$bin") >= max_mb)); then
        echo "FAIL $bin: $(size_mib "$bin") MiB is not under $max_mb MiB"; fail=1
    fi
done
exit $fail
