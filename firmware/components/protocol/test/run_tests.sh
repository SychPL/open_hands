#!/usr/bin/env sh
# Builds and runs the protocol host test with g++ (or CXX=clang++) and ASan/UBSan.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
comp=$(dirname "$here")
root=$(cd "$comp/../../.." && pwd)
mkdir -p "$here/build"
${CXX:-g++} -std=c++17 -Wall -Wextra -Werror -g -fsanitize=address,undefined -fno-sanitize-recover=all \
  -I "$comp/include" -I "$root/testvectors" \
  "$comp/src/protocol.cpp" "$here/test_protocol.cpp" -o "$here/build/test_protocol"
"$here/build/test_protocol"
