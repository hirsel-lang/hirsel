.[] | select(.path | contains("/api/")) | "\(.team):\(.path | split("/")[2])"
