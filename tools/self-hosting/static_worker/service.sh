#!/bin/bash
set -euo pipefail
test -p "$CONTROL" && test ! -L "$CONTROL" || exit 125
exec "${SYSTEMD_RUN:-systemd-run}" --system --no-ask-password --expand-environment=no --collect --wait --pipe \
  -p DynamicUser=yes -p 'Delegate=memory pids' -p DelegateSubgroup=authority \
  -p NoNewPrivileges=yes -p ProtectSystem=strict -p PrivateTmp=yes -p ProtectHome=yes \
  -p PrivateNetwork=yes -p PrivateDevices=yes -p ProtectProc=invisible -p PrivateIPC=yes \
  -p 'SystemCallFilter=~unshare setns' -p RestrictSUIDSGID=yes -p RestrictRealtime=yes \
  -p MemoryDenyWriteExecute=yes -p SystemCallArchitectures=native -p CapabilityBoundingSet= \
  -p TasksMax=3 -p MemoryMax=512M -p MemorySwapMax=0 -p LimitCORE=0 -p CPUQuota=100% \
  -p RuntimeMaxSec=300 -p KillMode=control-group -p OOMPolicy=kill -p UMask=0077 \
  -p TemporaryFileSystem=/private:rw,exec,nosuid,nodev,size=128M,mode=1777 \
  -p "BindReadOnlyPaths=$CONTROL:/control" -- /usr/bin/python3 -IBu -c "$(cat "$(dirname "$0")/authority.py")" "$@"
