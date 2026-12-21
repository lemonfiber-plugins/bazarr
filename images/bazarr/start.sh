#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -u
STOPPED_AS_ASKED=156
trap : INT TERM
cd /app/bazarr/bin
status=0
/lsiopy/bin/python3 /app/bazarr/bin/bazarr.py --no-update --config /config || status=$?
[ "$status" -eq "$STOPPED_AS_ASKED" ] && exit 0
exit "$status"
