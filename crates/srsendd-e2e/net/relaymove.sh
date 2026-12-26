#!/bin/bash
# Issue #108. A transfer that starts through the relay because the direct path is
# shut: the sender hears UDP and cannot answer, as behind some firewalls. Then the
# direct path opens in the middle. The transfer must move to it: the receiver ends
# on a direct path, and neither side shows a lost connection. Needs docker, sudo
# without a password, nsenter, ip, tc and iptables on the host, like cgnat.sh.
#
#   cargo build -p srsendd && cargo build -p srsendd-core --example test_relay
#   ROUNDS=20 crates/srsendd-e2e/net/relaymove.sh
#
# SENDER names another srsendd for the sending side (an older release).
# OPEN_AFTER is how many seconds after the first data on the relay the direct path
# opens (3). The receiver tries a direct connection now and then, and after one
# that came up and stayed on the relay it waits a minute: with a late opening the
# move comes at that next try, so give such a round a file that takes longer
# (OPEN_AFTER=40 SIZE_MB=600). KEEP=1 keeps the logs of the rounds that passed too.
set -u
cd "$(dirname "$0")/../../.."
T=$(realpath -m "${CARGO_TARGET_DIR:-target}/debug")
SRSENDD=$T/srsendd RELAY=$T/examples/test_relay
[ -x "$SRSENDD" ] && [ -x "$RELAY" ] || { echo "build srsendd and the test_relay example first"; exit 2; }
SENDER=$(realpath "${SENDER:-$SRSENDD}")
[ -x "$SENDER" ] || { echo "no sender at $SENDER"; exit 2; }
IMAGE=${IMAGE:-ubuntu:24.04}
ROUNDS=${ROUNDS:-10}
SIZE_MB=${SIZE_MB:-300}
LIMIT=${LIMIT:-240}
OPEN_AFTER=${OPEN_AFTER:-3}
OUT=${OUT:-/tmp/relaymove-out}
N=srsendd-relaymove
names="$N-relay $N-a $N-b"
clean() { docker rm -f $names >/dev/null 2>&1; docker network rm $N >/dev/null 2>&1; }
WORK=$(mktemp -d); mkdir -p "$OUT"
trap 'clean; rm -rf "$WORK"' EXIT
clean 2>/dev/null
docker network create --internal $N >/dev/null || exit 2
for c in relay a b; do
    docker run -d --name "$N-$c" --network $N -v "$SRSENDD":/b/srsendd:ro -v "$SENDER":/b/sender:ro \
        -v "$RELAY":/b/relay:ro -v "$WORK":/w "$IMAGE" sleep 3000 >/dev/null || exit 2
done
pid() { docker inspect -f '{{.State.Pid}}' "$1"; }
ns() { local c=$1; shift; sudo -n nsenter -t "$(pid "$c")" -n "$@"; }
ip_in() { docker inspect -f "{{(index .NetworkSettings.Networks \"$N\").IPAddress}}" "$1"; }
RELAY_IP=$(ip_in $N-relay)
docker exec -d $N-relay /b/relay 3340
sleep 2
URL=http://$RELAY_IP:3340/
# The sender's side is slow, so that the direct path opens in the middle.
IFACE=$(ns $N-a ip -o -4 route show default 2>/dev/null | awk '{print $5}' | head -1)
[ -n "$IFACE" ] || IFACE=eth0
ns $N-a tc qdisc add dev "$IFACE" root tbf rate 40mbit burst 64kb latency 100ms
scrub() { sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g; s/[0-9]{1,3}(\.[0-9]{1,3}){3}/<ip>/g'; }

fails=0
for round in $(seq 1 "$ROUNDS"); do
    rm -rf "$WORK"/*; mkdir -p "$WORK/out"
    head -c $((SIZE_MB * 1000000)) /dev/urandom > "$WORK/src.bin"
    # Shut: what the sender answers over UDP is dropped.
    ns $N-a iptables -F; ns $N-a ip6tables -F 2>/dev/null
    ns $N-a iptables -I OUTPUT -p udp -j DROP
    docker exec -d $N-a sh -c "/b/sender -v --relay $URL --no-mdns --no-port-mapping send /w/src.bin > /w/send.log 2>&1"
    ticket=
    for _ in $(seq 60); do ticket=$(grep -oE 'srs[0-9]endpoint[a-z0-9]+' "$WORK/send.log" 2>/dev/null | head -1); [ -n "$ticket" ] && break; sleep 0.5; done
    [ -n "$ticket" ] || { echo "FAIL  round $round: no ticket"; fails=$((fails+1)); continue; }
    start=$(date +%s)
    docker exec -d -w /w $N-b sh -c "timeout $LIMIT /b/srsendd -v --relay $URL --no-mdns --no-port-mapping recv --yes --out /w/out $ticket > /w/recv.log 2>&1; echo \$? > /w/recv.code"
    # Wait until the data moves through the relay, then open the direct path.
    data=
    for _ in $(seq 80); do grep -qaE '[0-9]+% .* relay' "$WORK/recv.log" 2>/dev/null && { data=yes; break; }; sleep 0.5; done
    began=$(grep -caE 'Path: relay' "$WORK/recv.log" 2>/dev/null)
    sleep "$OPEN_AFTER"
    opened=$(date +%s)
    ns $N-a iptables -F
    moved=
    while [ ! -f "$WORK/recv.code" ] && [ $(( $(date +%s) - start )) -lt $((LIMIT + 10)) ]; do
        [ -z "$moved" ] && grep -qa 'Path: direct' "$WORK/recv.log" 2>/dev/null && moved=$(( $(date +%s) - opened ))
        sleep 1
    done
    code=$(cat "$WORK/recv.code" 2>/dev/null || echo none); took=$(( $(date +%s) - start ))
    path=$(grep -oaE 'Path: [a-z]+' "$WORK/recv.log" | tail -1)
    lost=$(grep -ca 'Reconnecting' "$WORK/recv.log")
    stopped=$(grep -ca 'The receiver stopped' "$WORK/send.log")
    # What a person at the sender sees of the tries: a new sender says nothing, 0.1.0 warns.
    warned=$(grep -ca 'Warning: connection lost' "$WORK/send.log")
    why=
    [ "$code" = 0 ] || why="exit $code"
    cmp -s "$WORK/src.bin" "$WORK/out/src.bin" || why="$why, the file differs"
    [ "$began" -ge 1 ] || why="$why, it did not start on the relay"
    [ -n "$data" ] || why="$why, no data was seen on the relay"
    [ "$path" = "Path: direct" ] || why="$why, it ended on ${path:-no path}"
    [ "$lost" = 0 ] || why="$why, the receiver showed a lost connection"
    [ "$stopped" = 0 ] || why="$why, the sender showed a stopped receiver"
    if [ -z "$why" ]; then
        echo "ok    round $round: verified in $took s; the path opened after $((opened - start)) s and the transfer was direct ${moved:-?} s later; warnings at the sender: $warned"
    else
        echo "FAIL  round $round: ${why#, }, $took s; the path opened after $((opened - start)) s; warnings at the sender: $warned"
        tail -8 "$WORK/recv.log" | scrub | sed 's/^/      recv: /'
        tail -6 "$WORK/send.log" | scrub | sed 's/^/      send: /'
        mkdir -p "$OUT/round-$round"
        for f in send.log recv.log; do scrub < "$WORK/$f" > "$OUT/round-$round/$f"; done
        fails=$((fails+1))
    fi
    if [ -n "${KEEP:-}" ] && [ -z "$why" ]; then
        mkdir -p "$OUT/round-$round"
        for f in send.log recv.log; do scrub < "$WORK/$f" > "$OUT/round-$round/$f"; done
    fi
    docker exec $N-a sh -c 'pkill -f "sender.*send" || true' >/dev/null 2>&1
    docker exec $N-b sh -c 'pkill -f "srsendd.*recv" || true' >/dev/null 2>&1
done
echo "sender $("$SENDER" --version 2>/dev/null | head -1), failures: $fails of $ROUNDS"
exit $fails
