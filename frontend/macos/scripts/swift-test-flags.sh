#!/usr/bin/env bash
# Prints the extra arguments `swift build --build-tests` needs on this machine.
#
# With only the Command Line Tools installed (no Xcode), Swift Testing's macro plugin is not on
# the compiler's default plugin path and has to be named. `build_app` in
# frontend/macos/e2e/app.py, the one caller, builds the tests with these, locally and in CI.
set -euo pipefail
clt=/Library/Developer/CommandLineTools
if [ "$(xcode-select -p)" = "$clt" ] && [ -d "$clt/usr/lib/swift/host/plugins/testing" ]; then
  echo "-Xswiftc -plugin-path -Xswiftc $clt/usr/lib/swift/host/plugins/testing"
fi
