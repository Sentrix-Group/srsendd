#!/bin/sh
# Copies the certificate Caddy keeps for the relay to where the relay reads it.
# Usage: sync-cert.sh <hostname>
set -eu
host=$1
dest=/etc/iroh-relay
src=$(ls -td /var/lib/caddy/.local/share/caddy/certificates/*/"$host" | head -n 1)
for ext in key crt; do
    if ! cmp -s "$src/$host.$ext" "$dest/tls.$ext"; then
        install -o root -g iroh-relay -m 640 "$src/$host.$ext" "$dest/tls.$ext.new"
        mv "$dest/tls.$ext.new" "$dest/tls.$ext"
    fi
done
