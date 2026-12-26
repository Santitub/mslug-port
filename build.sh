#!/bin/bash
# Builds the port.
#   ./build.sh pc [--release]        mslug-sdl (debug by default)
#   ./build.sh pc --windows [--release]  mslug-sdl.exe for Windows
#       (MinGW; the first time it downloads SDL2 for MinGW to build/; leaves
#       SDL2.dll next to the .exe)
#   ./build.sh android [--release]   native library + one APK per
#       architecture (arm64-v8a, armeabi-v7a, x86_64) and the universal one
#       --debug-menu       another app, "Metal Slug DEBUG", installed next to
#                          the normal one, with the DEBUG tab and a bar with
#                          debug buttons on top of the game
#   Only on pc:
#       --with-interpreter   (default) full mslug-sdl: contains the 68000
#                          interpreter, which can also run the original ROM
#       --without-interpreter   mslug-port: only the port, without it.
#                          Smaller, but without start menu or multiplayer,
#                          and it stops if a routine is missing
#       --debug-menu       mslug-sdl-debug-menu: separate from the usual ones,
#                          with the DEBUG tab in the settings (booting to the
#                          test mode, the sound test or the scene selector,
#                          slow motion, frame by frame and data panel)
#       --title-info       the window title also shows the mode, the fps, the
#                          frame and, with --keep-going, the unported routines
#                          (by default it is just "Metal Slug")
#   ./build.sh debugger             mslug-debug: the game with panels
#       around it (tasks and objects, memory, palettes, forcing things...),
#       for Linux and always in release
# The result is also copied to ejecutables/{linux,windows,android}/. Also with
# cargo: `cargo pc [--release]` and `cargo android [--release]` (aliases in
# .cargo/config.toml).
set -eu
cd "$(dirname "$0")"
usage() {
    echo "usage: $0 pc [--windows] [--release] [--with-interpreter | --without-interpreter | --debug-menu] [--title-info] | android [--release] [--debug-menu] | debugger" >&2
    exit 2
}
[ $# -ge 1 ] || usage
target=$1
shift
release=0
windows=0
interpreter=
debug_menu=0
title_info=0
for a in "$@"; do
    case "$a" in
        --release | -r) release=1 ;;
        --windows | -w) windows=1 ;;
        --with-interpreter) interpreter=1 ;;
        --without-interpreter) interpreter=0 ;;
        --debug-menu) debug_menu=1 ;;
        --title-info) title_info=1 ;;
        *) usage ;;
    esac
done
if [ $debug_menu = 1 ] && { [ "$target" = debugger ] || [ "$interpreter" = 0 ]; }; then
    echo "--debug-menu only works for pc (with the interpreter) and android" >&2
    exit 2
fi
if [ "$target" = android ] && [ -n "$interpreter" ]; then
    echo "--with-interpreter and --without-interpreter only work for pc (on Android it is always included)" >&2
    exit 2
fi
if [ $title_info = 1 ] && [ "$target" != pc ]; then
    echo "--title-info only works for pc" >&2
    exit 2
fi
# Without the interpreter it is built in another folder, so as not to overwrite
# target/.
out=target
name=mslug-sdl
options=(-p mslug-sdl)
[ $title_info = 0 ] || options+=(--features title-info)
if [ "$interpreter" = 0 ]; then
    out=build/tsolo
    name=mslug-port
    options+=(--no-default-features)
    export CARGO_TARGET_DIR=$out
fi
if [ $debug_menu = 1 ] && [ "$target" = pc ]; then
    out=build/tdebug
    name=mslug-sdl-debug-menu
    options+=(--features debug-menu)
    export CARGO_TARGET_DIR=$out
fi
case "$target" in
    pc)
        if [ $windows = 1 ]; then
            # SDL2 development files for MinGW (the version sdl2-sys links).
            sdlver=2.30.12
            sdl=build/sdl2-mingw/SDL2-$sdlver/x86_64-w64-mingw32
            if [ ! -f "$sdl/lib/libSDL2.dll.a" ]; then
                mkdir -p build/sdl2-mingw
                curl -fL -o build/sdl2-mingw/sdl2.tar.gz \
                    "https://github.com/libsdl-org/SDL/releases/download/release-$sdlver/SDL2-devel-$sdlver-mingw.tar.gz"
                tar -xzf build/sdl2-mingw/sdl2.tar.gz -C build/sdl2-mingw
            fi
            triple=x86_64-pc-windows-gnu
            rustup target list --installed | grep -qx $triple || rustup target add $triple
            export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
            export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L $PWD/$sdl/lib"
            if [ $release = 1 ]; then
                cargo build --release --target $triple "${options[@]}"
                dir=$out/$triple/release
            else
                cargo build --target $triple "${options[@]}"
                dir=$out/$triple/debug
            fi
            cp "$sdl/bin/SDL2.dll" "$dir/"
            mkdir -p ejecutables/windows
            cp "$dir/mslug-sdl.exe" "ejecutables/windows/$name.exe"
            cp "$dir/SDL2.dll" ejecutables/windows/
            echo "done: ejecutables/windows/$name.exe (with SDL2.dll)"
        else
            if [ $release = 1 ]; then
                cargo build --release "${options[@]}"
                dir=$out/release
            else
                cargo build "${options[@]}"
                dir=$out/debug
            fi
            mkdir -p ejecutables/linux
            cp "$dir/mslug-sdl" "ejecutables/linux/$name"
            echo "done: ejecutables/linux/$name"
        fi
        ;;
    android)
        gradle=()
        suffix=
        if [ $debug_menu = 1 ]; then
            gradle=(-PdebugMenu)
            suffix=-debug-menu
        fi
        if [ $release = 1 ]; then
            kind=release
            android/build-native.sh
            (cd android && ./gradlew assembleRelease -q ${gradle[@]+"${gradle[@]}"})
        else
            kind=debug
            android/build-native.sh --debug
            (cd android && ./gradlew assembleDebug -q ${gradle[@]+"${gradle[@]}"})
        fi
        # One APK per architecture and the universal one (splits of
        # app/build.gradle).
        dir=android/app/build/outputs/apk/$kind
        mkdir -p ejecutables/android
        echo "done ($kind):"
        for abi in arm64-v8a armeabi-v7a x86_64 universal; do
            apk=$dir/app-$abi-$kind.apk
            [ -f "$apk" ] || { echo "$apk is missing" >&2; exit 1; }
            cp "$apk" "ejecutables/android/app-$abi-$kind$suffix.apk"
            echo "  ejecutables/android/app-$abi-$kind$suffix.apk"
        done
        ;;
    debugger)
        CARGO_TARGET_DIR=build/tdebug cargo build --release -p mslug-debug
        mkdir -p ejecutables/linux
        cp build/tdebug/release/mslug-debug ejecutables/linux/
        echo "done: ejecutables/linux/mslug-debug"
        ;;
    *) usage ;;
esac
