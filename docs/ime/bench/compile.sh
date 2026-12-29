set -eu
f="$PWD/ZenzBackend.xcframework/macos-arm64_x86_64"
clang++ -std=c++17 -O2 -Iaz/Sources/CZenzBackend/include score.cpp -F"$f" -framework ZenzBackend -Wl,-rpath,"$f" -o score
