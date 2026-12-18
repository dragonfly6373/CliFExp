#!/usr/bin/env bash
# Verifies that release binaries need no dynamic library outside the OS (adr/0011, NFR-4). T005 spike;
# T063 promotes it to scripts/ for the release pipeline.
#   ELF (Linux musl): no PT_INTERP program header and no dynamic section.
#   PE (Windows MSVC): every imported DLL is an OS DLL, and no CRT DLL (vcruntime/ucrtbase/msvcp/api-ms-win-crt).
#   Mach-O (macOS): every linked dylib lives under /usr/lib or /System (needs otool or llvm-otool).
# Usage: check-static.sh <binary>...   Needs readelf (binutils) and llvm-readobj (rustup llvm-tools component).
set -euo pipefail

readobj=${LLVM_READOBJ:-$(command -v llvm-readobj || true)}
if [[ -z "$readobj" ]]; then
    readobj=$(find "$(rustc --print sysroot)/lib/rustlib" -name llvm-readobj -type f 2>/dev/null | head -1 || true)
fi

# OS DLLs that are always present on Windows 10+. Anything else is a redistributable and fails.
win_os_dlls='^(advapi32|bcrypt|bcryptprimitives|combase|crypt32|gdi32|kernel32|ntdll|ole32|oleaut32|secur32|shell32|shlwapi|user32|userenv|uxtheme|winmm|ws2_32|api-ms-win-core-[a-z0-9-]+)\.dll$'
win_crt_dlls='^(vcruntime[0-9_]*|msvcp[0-9_]*|ucrtbase|api-ms-win-crt-[a-z0-9-]+)\.dll$'

fail=0
for bin in "$@"; do
    kind=$(file -b "$bin")
    case "$kind" in
        ELF*)
            if readelf -lW "$bin" | grep -q 'INTERP' || readelf -dW "$bin" | grep -q 'NEEDED'; then
                echo "FAIL $bin: dynamically linked"; readelf -dW "$bin" | grep NEEDED || true; fail=1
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
        *) echo "FAIL $bin: unknown binary format: $kind"; fail=1 ;;
    esac
done
exit $fail
