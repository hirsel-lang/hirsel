byte() { printf '%b' "\\$(printf '%03o' "$1")"; }
word() { byte "$1"; printf '\0\0\0\0\0\0\0'; }
field() { byte "${#1}"; printf '\0\0\0%s' "$1"; }
launch() {
    local mode=$1 program=$2 setting=$3
    local image=$program
    if [[ $arch == arm64 ]]; then image=./emulator; fi
    {
        byte "$mode"
        if [[ $arch == arm64 ]]; then byte 1; else byte 0; fi
        printf '\0\0\0\0\1'
        word 1
        byte 1
        word 1
        word 1
        printf '\1\130\0\0\0'
        head -c56 /dev/zero
        if [[ $mode == 6 ]]; then head -c32 /dev/zero
        else sha256sum "child/$image" | cut -d' ' -f1 | xxd -r -p; fi
        field "$image"
        if [[ $arch == arm64 ]]; then word 2; field "$image"; else word 1; fi
        field "$program"
        word 1
        field "$setting"
    } >frame
    echo "$arch supervised $program case $mode" >&2
    ../client 8<frame || { echo "supervision failed $?" >&2; exit 1; }
}
