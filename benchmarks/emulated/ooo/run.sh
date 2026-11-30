#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
work="$repo/generated/direct-machine/ooo-replay"
mkdir -p "$work"
cd "$work"
cp "$here/driver.rs" "$here/main.c" .
if [[ -f "$repo/.tools/env.sh" ]]; then source "$repo/.tools/env.sh"; fi

simeng_tar=simeng-0.9.6.tar.gz
capstone_rev=51cc803b8a864e29e45f77f23ad576aabc2866c8
if [[ ! -f "$simeng_tar" ]]; then
    curl -fL "https://codeload.github.com/UoB-HPC/SimEng/tar.gz/refs/tags/0.9.6" -o "$simeng_tar"
fi
if [[ ! -f capstone.tar.gz ]]; then
    curl -fL "https://codeload.github.com/UoB-HPC/capstone/tar.gz/$capstone_rev" -o capstone.tar.gz
fi
sha256sum -c <<EOF
471e58e41cfd75a586e4e7ffe21a60c02dd5e9bbda9be3fc66e22ac007242579  $simeng_tar
6790a7636cb79b56d07f8d6e27678e4715a676e8540fa59fd2cafdef3a01cd63  capstone.tar.gz
EOF
tar -xf "$simeng_tar"
patch -s -p1 -d SimEng-0.9.6 < "$here/simeng.patch"
mkdir -p capstone-src
tar -xf capstone.tar.gz --strip-components=1 -C capstone-src
cmake -S SimEng-0.9.6 -B sim-build -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_CXX_FLAGS_RELEASE='-O1 -DNDEBUG' -DCMAKE_C_FLAGS_RELEASE='-O1 -DNDEBUG' \
    -DSIMENG_ENABLE_TESTS=OFF "-DFETCHCONTENT_SOURCE_DIR_CAPSTONE-LIB=$work/capstone-src"
cmake --build sim-build --target simeng -j "${JOBS:-2}"
mkdir -p sim-build/specialFiles
sed -e 's/Heap-Size: 1073741824/Heap-Size: 33554432/' \
    -e 's/Generate-Special-Dir: True/Generate-Special-Dir: False/' \
    SimEng-0.9.6/configs/tx2.yaml > thunderx2.yaml
sed 's/Access-Latency: 4/Access-Latency: 8/' thunderx2.yaml > thunderx2-8.yaml

mkdir -p tag
git -C "$repo" archive b4fc69486017ee92590f5461cf1f6fe9557da3e5 src | tar -x -C tag
flags=(--edition=2021 -Copt-level=3 -Cpanic=abort -Ctarget-cpu=thunderx2t99
       -Ccodegen-units=1 -Cembed-bitcode=yes -Crelocation-model=static)
cflags=(-O2 -march=armv8-a -fno-pie -no-pie -static -ffunction-sections -fdata-sections)
for rev in release current; do
    src=../../../src
    if [[ "$rev" == release ]]; then src=tag/src; fi
    rustc "${flags[@]}" --crate-name glyphpack --crate-type rlib "$src/lib.rs" -o "libglyphpack_$rev.rlib"
    rustc "${flags[@]}" -Clto=thin --crate-name simdriver --crate-type staticlib driver.rs \
        --extern "glyphpack=libglyphpack_$rev.rlib" -o "libdriver_$rev.a"
    args=(main.c "libdriver_$rev.a" -ldl -lpthread -lm)
    gcc "${cflags[@]}" -Wl,--gc-sections,--section-start=.gpmarks=0x18000 "${args[@]}" -o "guest_$rev"
    for layout in plain shifted; do
        link_options=-Wl,--gc-sections,--section-start=.gpmarks=0x18000
        if [[ "$layout" == shifted ]]; then
            link_options=-Wl,--gc-sections,--section-start=.text=0x400340,--section-start=.gpmarks=0x18000
        fi
        # Static glibc initializes its usual TLS, malloc, and feature discovery.
        # The compiler's exception-frame registration needs pointer-authentication
        # instructions absent from the TX2 decoder. The guest uses panic=abort.
        gcc -nostartfiles "$(gcc -print-file-name=crt1.o)" "$(gcc -print-file-name=crti.o)" \
            "${cflags[@]}" "$link_options" "${args[@]}" "$(gcc -print-file-name=crtn.o)" -o "${layout}_$rev"
    done
done
sha256sum plain_{release,current} shifted_{release,current} > elf.sha256
python3 "$here/measure.py" "$work" "$here/cases.csv" --jobs "${JOBS:-2}" --output "$work/ooo.csv"
