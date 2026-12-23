# Normalize the pinned LP64 ABI to the names used in the bare kernel.
# C headers may precede the Hirsel sources. Their prototypes must agree with
# every definition found, up to the width of each word. Structs match any value.
function width(s) {
    if (s ~ /[*[]/) return "u64"
    gsub(/(^| )(const|extern|struct) /, " ", s)
    sub(/^ +/, "", s)
    sub(/[^A-Za-z0-9_].*/, "", s)
    if (s ~ /^(u64|i64|fn|Ptr|MutPtr|u?int64_t|size_t|uintptr_t)$/) return "u64"
    if (s ~ /^(u32|i32|u?int32_t|int|unsigned)$/) return "u32"
    if (s ~ /^(u16|u?int16_t)$/) return "u16"
    if (s ~ /^(u8|i8|bool|u?int8_t)$/) return "u8"
    if (s == "" || s == "void") return "void"
    return "?"
}
function shape(args, result,    parts, count, i, out) {
    while (match(args, /\([^()]*\)(->[A-Za-z0-9_]+)?/))
        args=substr(args, 1, RSTART-1) "*" substr(args, RSTART+RLENGTH)
    if (args ~ /^ *(void)? *$/) args=""
    count=split(args, parts, ",")
    out=width(result) " " count
    for (i=1; i<=count; ++i) out=out " " width(parts[i])
    return out
}
function agree(a, b,    x, y, count, i) {
    count=split(a, x, " ")
    if (split(b, y, " ")!=count) return 0
    for (i=1; i<=count; ++i) if (x[i]!=y[i] && x[i]!="?" && y[i]!="?") return 0
    return 1
}
function prototype(s,    name, args) {
    if (s ~ /[{}]/ || !match(s, /hirsel_core_[a-z0-9_]+ *\(/)) return
    name=substr(s, RSTART, RLENGTH)
    sub(/ *\($/, "", name)
    args=substr(s, RSTART+RLENGTH)
    sub(/\)[^)]*$/, "", args)
    declared[name, ++declarations[name]]=shape(args, substr(s, 1, RSTART-1))
    origin[name, declarations[name]]=FILENAME
}
function carrier(s) {
    if (s == "ptr" || s == "ctx" || s == "Clean") return "u64"
    if (s == "Value") return "ValueLayout"
    if (s == "Layout") return "TaskLayout"
    if (s == "Entry" || s == "Body") return "fn(u64,u64,u64)->u8"
    if (s ~ /^(Catch|Growth|PostedSnapshot|ReceiveOutcome|Resize|StaticFrozen|SharedNew|TryJoin|LatestNew|IsolateEnter)$/) return "Pair"
    if (s == "PostedNew") return "Posted"
    if (s == "SpawnUnit") return "UnitSpawn"
    if (s == "IsolateCatch") return "Catch"
    if (s == "ChannelNew" || s == "ConnNew") return "Channel"
    if (s == "ReceiveUntil" || s == "SendOutcome") return "Transfer"
    if (s == "void") return ""
    return s
}
FILENAME ~ /\.h$/ {
    if (/^ *#/) next
    sub(/\/\/.*/, "")
    text=text " " $0
    gsub(/\/\*([^*]|\*+[^*\/])*\*+\//, " ", text)
    if (text ~ /\/\*/) next
    while (match(text, /[;{}]/)) {
        chunk=substr(text, 1, RSTART-1)
        text=substr(text, RSTART+1)
        prototype(chunk)
    }
    next
}
NR == FNR {
    split($2, wire, /[()]/)
    count=split(wire[2], fields, ",")
    args=""
    for (i=1; i<=count; ++i) {
        field=carrier(fields[i])
        args=args (i==1 ? "" : ",") field
    }
    expected["hirsel_core_" $1]="(" args ")" (wire[1] == "void" ? "" : "->" carrier(wire[1]))
    next
}
/^(@private_kernel +)?pub fn hirsel_core_/ {
    line=$0
    sub(/^.*pub fn /, "", line)
    name=line
    sub(/\(.*/, "", name)
    if (!(name in expected) && !(name in declarations)) next
    while (line !~ /\{/ && (getline > 0)) line=line " " $0
    sub(/^[^(]*/, "", line)
    sub(/ (noalloc|\{).*/, "", line)
    gsub(/[a-z_0-9]+: *| /, "", line)
    sub(/,\)/, ")", line)
    if (name in got) {print "duplicate declaration", name; failed=1}
    got[name]=line
    args=line
    sub(/^\(/, "", args)
    result=args
    if (!sub(/^.*\)->/, "", result)) result=""
    if (!sub(/\)->[^()]*$/, "", args)) sub(/\)$/, "", args)
    defined[name]=shape(args, result)
}
END {
    for (name in expected) {
        if (expected[name]!=got[name]) {
            print name, "expected", expected[name], "got", got[name]
            failed=1
        }
    }
    for (name in declarations) for (i=1; i<=declarations[name]; ++i) {
        if (name in defined && !agree(declared[name, i], defined[name])) {
            print name, "declared", declared[name, i], "in", origin[name, i], "defined", got[name]
            failed=1
        }
    }
    if (failed) exit 1
}
