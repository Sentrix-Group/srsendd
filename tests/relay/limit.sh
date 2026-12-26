#!/bin/sh
# Loads deploy/relay/limit.nft with a 2 MB allowance in a network namespace and
# checks the slow lane and the connection limit. Needs root, nft and python3.
set -eu
rules=$(cd "$(dirname "$0")/../.." && pwd)/deploy/relay/limit.nft
s=srl$$s a=srl$$a b=srl$$b
work=$(mktemp -d)
trap 'kill $server 2>/dev/null || true; for n in $s $a $b; do ip netns del $n 2>/dev/null; done; rm -rf "$work"' EXIT
server=

for n in $s $a $b; do ip netns add $n; ip -n $n link set lo up; done
ip -n $s link add toa type veth peer name eth0 netns $a
ip -n $s link add tob type veth peer name eth0 netns $b
ip -n $s addr add 10.9.1.1/24 dev toa
ip -n $s addr add fd00:9:1::1/64 dev toa nodad
ip -n $s addr add 10.9.2.1/24 dev tob
ip -n $a addr add 10.9.1.2/24 dev eth0
ip -n $a addr add fd00:9:1::2/64 dev eth0 nodad
ip -n $a addr add fd00:9:1::3/64 dev eth0 nodad
ip -n $b addr add 10.9.2.2/24 dev eth0
ip -n $s link set toa up; ip -n $s link set tob up
ip -n $a link set eth0 up; ip -n $b link set eth0 up

sed 's/quota over [0-9]* mbytes/quota over 2 mbytes/' "$rules" >"$work/limit.nft"
ip netns exec $s nft -f "$work/limit.nft"

cat >"$work/server.py" <<'PY'
import socket, threading
s = socket.create_server(("::", 443), family=socket.AF_INET6, dualstack_ipv6=True, backlog=128)
def sink(c):
    while c.recv(65536): pass
while True:
    threading.Thread(target=sink, args=(s.accept()[0],), daemon=True).start()
PY
ip netns exec $s python3 "$work/server.py" &
server=$!
sleep 1

# seconds <namespace> <server address> <bytes>: how long sending them takes
seconds() {
    ip netns exec "$1" python3 -c '
import socket, sys, time
c = socket.create_connection((sys.argv[1], 443)); t = time.time()
c.sendall(bytes(int(sys.argv[2]))); c.shutdown(socket.SHUT_WR); c.recv(1)
print(int(time.time() - t))' "$2" "$3"
}
fail() { echo "FAIL: $1"; exit 1; }

[ "$(seconds $a 10.9.1.1 1000000)" -lt 2 ] || fail "slow before the allowance is used"
seconds $a 10.9.1.1 2000000 >/dev/null
[ "$(seconds $a 10.9.1.1 800000)" -ge 3 ] || fail "not slowed above the allowance"
[ "$(seconds $b 10.9.2.1 1000000)" -lt 2 ] || fail "another address is slow too"

# 25 and 25 connections from two addresses of one /64, then one more.
ip netns exec $a python3 -c '
import socket, sys
def dial(src): return socket.create_connection(("fd00:9:1::1", 443), source_address=(src, 0))
held = [dial("fd00:9:1::2") for _ in range(25)] + [dial("fd00:9:1::3") for _ in range(25)]
try: dial("fd00:9:1::2")
except ConnectionRefusedError: sys.exit(0)
sys.exit(1)' || fail "the 51st connection was let in"
echo "PASS: limit.nft"
