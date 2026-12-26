#!/bin/sh
# Runs deploy/relay/budget.sh against a fake relay, metrics page and calendar.
set -eu
script=$(cd "$(dirname "$0")/../.." && pwd)/deploy/relay/budget.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin" "$work/state"
echo active >"$work/unit"
echo 1 >"$work/run"

cat >"$work/bin/systemctl" <<FAKE
#!/bin/sh
case \$1 in
is-active) [ "\$(cat "$work/unit")" = active ] ;;
show) cat "$work/run" ;;
stop) echo stopped >"$work/unit" ;;
start) echo active >"$work/unit"; echo \$((\$(cat "$work/run") + 1)) >"$work/run"; echo 0 >"$work/sent" ;;
esac
FAKE
cat >"$work/bin/curl" <<FAKE
#!/bin/sh
echo "relayserver_bytes_sent_total \$(cat "$work/sent")"
FAKE
cat >"$work/bin/date" <<FAKE
#!/bin/sh
case \$* in *%Y-%m) cut -c1-7 "$work/today" ;; *) cat "$work/today" ;; esac
FAKE
chmod +x "$work/bin/"*

# tick <date> <bytes the relay says it sent> [limit]
tick() {
    echo "$1" >"$work/today"
    [ "$(cat "$work/unit")" = active ] && echo "$2" >"$work/sent"
    PATH="$work/bin:$PATH" STATE_DIRECTORY="$work/state" LIMIT_BYTES=${3:-1000} sh "$script" >/dev/null
}
is() {
    . "$work/state/state"
    got="$(cat "$work/unit") $total $all $since"
    [ "$got" = "$2" ] || { echo "FAIL: $1: got '$got', want '$2'"; exit 1; }
}

tick 2026-01-30 400
is "under the limit" "active 400 400 2026-01-30"
tick 2026-01-31 1200
is "stopped at the limit" "stopped 1200 1200 2026-01-30"
tick 2026-01-31 0
is "stays stopped" "stopped 1200 1200 2026-01-30"
tick 2026-02-01 0
is "started in the new month" "active 0 1200 2026-01-30"
tick 2026-02-01 300
is "the total goes on" "active 300 1500 2026-01-30"

# LIMIT_BYTES=0 counts and never stops.
tick 2026-02-02 5000 0
is "no limit" "active 5000 6200 2026-01-30"

# A state file from before the all-time total.
echo "last_month=2026-02 total=700 last=5000 run=$(cat "$work/run") stopped=no" >"$work/state/state"
tick 2026-02-03 5100 0
is "old state file" "active 800 800 2026-02-01"
echo "PASS: budget.sh"
