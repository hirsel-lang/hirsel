# Normalize the pinned LP64 ABI to the names used in the bare kernel.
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
    if (!(name in expected)) next
    while (line !~ /\{/ && (getline > 0)) line=line " " $0
    sub(/^[^(]*/, "", line)
    sub(/ noalloc.*/, "", line)
    gsub(/[a-z_0-9]+: *| /, "", line)
    sub(/,\)/, ")", line)
    if (name in got) {print "duplicate declaration", name; failed=1}
    got[name]=line
}
END {
    for (name in expected) {
        if (expected[name]!=got[name]) {
            print name, "expected", expected[name], "got", got[name]
            failed=1
        }
    }
    if (failed) exit 1
}
