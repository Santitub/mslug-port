#!/bin/bash
# Builds the game's native library (crate mslug-android) for Android and leaves
# it in app/src/main/jniLibs/<abi>/libmslug.so. Usage: android/build-native.sh
# [--debug] [abi...] (default: armeabi-v7a arm64-v8a x86_64, optimised) Needs
# the NDK (ANDROID_NDK_HOME or the newest of $ANDROID_HOME/ndk), cargo-ndk and
# the rustup targets (armv7-linux-androideabi, aarch64-linux-android,
# x86_64-linux-android).
set -eu
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:=$HOME/Android/Sdk}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    ANDROID_NDK_HOME=$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)
fi
export ANDROID_NDK_HOME
PROFILE=(--release)
if [ "${1:-}" = "--debug" ]; then
    PROFILE=()
    shift
fi
ABIS=("$@")
[ ${#ABIS[@]} -eq 0 ] && ABIS=(armeabi-v7a arm64-v8a x86_64)
args=()
for a in "${ABIS[@]}"; do args+=(-t "$a"); done
cargo ndk "${args[@]}" --platform 26 -o android/app/src/main/jniLibs build "${PROFILE[@]}" -p mslug-android
ls -la android/app/src/main/jniLibs/*/libmslug.so
