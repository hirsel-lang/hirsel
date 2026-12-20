# Read the literal layout lists and signature dictionaries from shell-abi.txt.
# Network extends Tasks, Sim extends Network. Each replaces the version line.
/^_[A-Z]+_LAYOUT = \[/ { layout=$1; next }
/^_[A-Z]+_FUNCTIONS = \{/ { functions=$1; next }
/^\]/ { layout=""; next }
/^}/ { functions=""; next }
layout && /^    "/ {
    split($0, part, "\"")
    line[layout, ++lengths[layout]]=part[2]
}
functions && /^    "/ && (functions!="_SIM_FUNCTIONS" || sim) {
    split($0, part, "\"")
    if (part[2] in signatures || !part[4]) exit 1
    signatures[part[2]]=part[4]
}
END {
    if (sim) for (i=1; i<=lengths["_SIM_LAYOUT"]; ++i) print line["_SIM_LAYOUT",i] > header
    for (i=1+sim; i<=lengths["_NETWORK_LAYOUT"]; ++i) print line["_NETWORK_LAYOUT",i] > header
    for (i=2; i<=lengths["_TASK_LAYOUT"]; ++i) print line["_TASK_LAYOUT",i] > header
    for (name in signatures) print name, signatures[name]
}
