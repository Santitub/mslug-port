#!/bin/bash
# Deletes everything built: the cargo folders (target/ and the test ones of
# build/ and tools/) and the Android ones (native libraries, Gradle outputs and
# its project cache).
#   ./clean.sh             deletes
#   ./clean.sh --dry-run   only shows what it would delete and the space it takes
# It does not touch ejecutables/, records/, internal/ or the rest of build/
# (captures, saved executables, SDL2 for Windows...).
set -eu
cd "$(dirname "$0")"
dry=0
case "${1:-}" in
    "") ;;
    --dry-run | -n) dry=1 ;;
    *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac

doomed=()
# The cargo folders are recognised by the CACHEDIR.TAG that cargo leaves in
# them.
for d in target build/* tools/*/target; do
    if [ ! -L "$d" ] && grep -qs 'created by cargo' "$d/CACHEDIR.TAG"; then
        doomed+=("$d")
    fi
done
for d in android/app/src/main/jniLibs android/app/build android/build android/.gradle; do
    if [ -d "$d" ]; then
        doomed+=("$d")
    fi
done

if [ ${#doomed[@]} = 0 ]; then
    echo "already clean"
    exit 0
fi
du -shc -- "${doomed[@]}"
if [ $dry = 1 ]; then
    echo "nothing was deleted (--dry-run)"
    exit 0
fi
# So that Gradle does not keep the files open.
if [ -x android/gradlew ] && [ -d android/.gradle ]; then
    (cd android && ./gradlew --stop -q) >/dev/null 2>&1 || true
fi
rm -rf -- "${doomed[@]}"
echo "clean"
