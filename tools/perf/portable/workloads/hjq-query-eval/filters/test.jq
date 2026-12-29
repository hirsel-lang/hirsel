.[] | select(.path | test("^/api/users/[0-9]+$")) | .id
