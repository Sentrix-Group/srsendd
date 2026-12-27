#!/bin/bash
# Both devices behind NAT that maps every destination to its own port, as mobile
# networks do (carrier grade NAT): nobody can reach them from outside, and only a
# relay can carry the transfer. Two cases: UDP allowed through the NAT, and UDP
# dropped. Needs docker, sudo without a password, nsenter, ip and iptables on the
# host. It starts containers on internal docker networks, which have no internet,
# and removes them at the end.
#
#   cargo build -p srsendd && cargo build -p srsendd-core --example test_relay
#   crates/srsendd-e2e/net/cgnat.sh
set -u
cd "$(dirname "$0")/../../.."
T=${CARGO_TARGET_DIR:-target}/debug
SRSENDD=$PWD/$T/srsendd RELAY=$PWD/$T/examples/test_relay
[ -x "$SRSENDD" ] && [ -x "$RELAY" ] || { echo "build srsendd and the test_relay example first"; exit 2; }
IMAGE=${IMAGE:-ubuntu:24.04}
N=srsendd-cgnat
names="$N-relay $N-gwa $N-gwb $N-a $N-b"
clean() {
    # What a container wrote belongs to root where docker runs as root.
    docker exec $N-b rm -rf /w/out >/dev/null 2>&1
    docker rm -f $names >/dev/null 2>&1
    docker network rm $N-pub $N-lana $N-lanb >/dev/null 2>&1
    rm -rf "$WORK"
}
WORK=$(mktemp -d)
trap clean EXIT
clean 2>/dev/null; WORK=$(mktemp -d)

for n in pub lana lanb; do docker network create --internal $N-$n >/dev/null || exit 2; done
box() { # name network
    docker run -d --name "$1" --network "$2" -v "$SRSENDD":/b/srsendd:ro -v "$RELAY":/b/relay:ro \
        -v "$WORK":/w "$IMAGE" sleep 900 >/dev/null || exit 2
}
box $N-relay $N-pub; box $N-gwa $N-pub; box $N-gwb $N-pub; box $N-a $N-lana; box $N-b $N-lanb
docker network connect $N-lana $N-gwa; docker network connect $N-lanb $N-gwb
pid() { docker inspect -f '{{.State.Pid}}' "$1"; }
ns() { local c=$1; shift; sudo -n nsenter -t "$(pid "$c")" -n "$@"; }
ip_in() { docker inspect -f "{{(index .NetworkSettings.Networks \"$2\").IPAddress}}" "$1"; }
iface_of() { # container, ip -> interface name
    ns "$1" ip -o -4 addr show | awk -v ip="$2" '$4 ~ "^"ip"/" {print $2}'
}
RELAY_IP=$(ip_in $N-relay $N-pub)
GWA_PUB=$(ip_in $N-gwa $N-pub); GWB_PUB=$(ip_in $N-gwb $N-pub)
GWA_LAN=$(ip_in $N-gwa $N-lana); GWB_LAN=$(ip_in $N-gwb $N-lanb)
for g in a b; do
    ns $N-gw$g sysctl -qw net.ipv4.ip_forward=1
    eval pub=\$GW${g^^}_PUB
    ns $N-gw$g iptables -t nat -A POSTROUTING -o "$(iface_of $N-gw$g "$pub")" -j MASQUERADE --random-fully
done
pubnet=$(docker network inspect -f '{{(index .IPAM.Config 0).Subnet}}' $N-pub)
ns $N-a ip route add "$pubnet" via "$GWA_LAN"
ns $N-b ip route add "$pubnet" via "$GWB_LAN"
docker exec -d $N-relay /b/relay 3340
sleep 2
URL=http://$RELAY_IP:3340/

fails=0
run() { # label
    docker exec $N-b rm -rf /w/out; rm -rf "$WORK"/*; head -c 3000000 /dev/urandom > "$WORK/src.bin"
    docker exec -d $N-a sh -c "/b/srsendd -v --relay $URL --no-port-mapping send /w/src.bin > /w/send.log 2>&1"
    local ticket=
    for _ in $(seq 60); do ticket=$(grep -oE 'srs[0-9]endpoint[a-z0-9]+' "$WORK/send.log" 2>/dev/null | head -1); [ -n "$ticket" ] && break; sleep 0.5; done
    [ -n "$ticket" ] || { echo "FAIL  $label: no ticket"; fails=$((fails+1)); return; }
    local start=$(date +%s)
    docker exec -w /w $N-b timeout 120 /b/srsendd -v --relay $URL --no-port-mapping recv --yes --out /w/out "$ticket" > "$WORK/recv.log" 2>&1
    local code=$? took=$(( $(date +%s) - start ))
    local path=$(grep -oE 'Path: [a-z]+' "$WORK/recv.log" | tail -1)
    if [ $code -eq 0 ] && cmp -s "$WORK/src.bin" "$WORK/out/src.bin" && [ "$path" = "Path: relay" ]; then
        echo "ok    $1: received, verified, $path, $took s"
    else
        echo "FAIL  $1: exit $code, ${path:-no path}, $took s"; tail -5 "$WORK/recv.log" | sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g; s/^/      /'; fails=$((fails+1))
    fi
    docker exec $N-a sh -c 'pkill -f "srsendd.*send" || true' >/dev/null 2>&1
}
label="both behind NAT, UDP allowed";   run "$label"
for g in a b; do ns $N-gw$g iptables -A FORWARD -p udp -j DROP; done
label="both behind NAT, UDP dropped";   run "$label"
exit $fails
