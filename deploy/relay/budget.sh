#!/bin/sh
# Stops the relay once it has sent LIMIT_BYTES in one calendar month (UTC) and
# starts it again in the next month. LIMIT_BYTES=0 only counts. Run every minute.
set -eu
limit=${LIMIT_BYTES:-500000000000}
metrics=${METRICS_URL:-http://127.0.0.1:9090/metrics}
unit=iroh-relay.service
state=${STATE_DIRECTORY:-/var/lib/iroh-relay-budget}
month=$(date -u +%Y-%m)

last_month=$month total=0 last=0 run=none stopped=no all='' since=''
[ -f "$state/state" ] && . "$state/state"
# A state file from before the all-time total goes on from its month total.
[ -n "$all" ] || all=$total
if [ -z "$since" ]; then
    since=$(date -u +%F)
    [ "$total" -eq 0 ] || since=$last_month-01
fi

if [ "$last_month" != "$month" ]; then
    total=0
    if [ "$stopped" = yes ]; then
        systemctl start "$unit"
        stopped=no
    fi
fi

if systemctl is-active --quiet "$unit"; then
    # The counter starts at zero with every start of the relay.
    now_run=$(systemctl show -p InvocationID --value "$unit")
    [ "$now_run" = "$run" ] || last=0
    run=$now_run
    if body=$(curl -fsS -m 10 "$metrics"); then
        now=$(printf '%s\n' "$body" |
            awk '$1 == "relayserver_bytes_sent_total" { s = $2 } END { printf "%.0f", s }')
        total=$((total + now - last))
        all=$((all + now - last))
        last=$now
    fi
    if [ "$limit" -gt 0 ] && [ "$total" -ge "$limit" ]; then
        echo "monthly budget reached: $total bytes, stopping $unit"
        systemctl stop "$unit"
        stopped=yes
    fi
fi

printf 'last_month=%s total=%s last=%s run=%s stopped=%s all=%s since=%s\n' \
    "$month" "$total" "$last" "${run:-none}" "$stopped" "$all" "$since" > "$state/state.new"
mv "$state/state.new" "$state/state"
