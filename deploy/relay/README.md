# Run your own relay

A relay helps two devices find each other and carries the data when they cannot
reach each other directly. It only ever sees encrypted data. It does see IP
addresses, endpoint ids, times and byte counts.

srsendd uses `relay-jkt.sentrixgroup.id` and `relay.sentrixgroup.id`, and the
public [n0](https://n0.computer) relays only with `--relay n0`. These steps set
up your own.

## Requirements

- A Linux server with systemd, a public IPv4 address (IPv6 too if it has one)
  and traffic to spare: every relayed byte comes in and goes out again.
- A domain name you control.
- [Caddy](https://caddyserver.com) on that server, on ports 80 and 443.
- Rust, to build the relay.

The files in this folder use `relay.example.com`. Replace it everywhere:

```sh
sed -i 's/relay\.example\.com/relay.yourdomain.org/g' *.toml *.service Caddyfile.example
```

## 1. DNS

| Type | Name | Content |
|---|---|---|
| A | `relay` | the server's IPv4 address |
| AAAA | `relay` | its IPv6 address, if it has one |

The name must resolve to the server itself. With Cloudflare, set the record to
"DNS only": the proxy does not pass UDP. Check with `dig +short relay.yourdomain.org`.

## 2. Firewall

| Port | Used for |
|---|---|
| 80/tcp, 443/tcp | Caddy: certificate and relay traffic |
| 7842/udp | QUIC address discovery, which makes direct connections possible |

```sh
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw allow 7842/udp comment 'iroh-relay'
```

Ports 3340, 3443 and 9090 (metrics) listen on loopback only. Do not open them.

## 3. TLS

Caddy gets the certificate. Add `Caddyfile.example` to your Caddyfile, check it
and reload:

```sh
sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
sudo systemctl reload caddy
```

The example answers only to your relay's name. A request for another name or
for the bare address gets 410 on port 80 and no connection on 443, so nobody
can show your relay under a domain of theirs.

The relay needs the same certificate for 7842/udp. `sync-cert.sh` copies it from
Caddy's storage, and a timer keeps the copy current. The script expects the
storage of the Caddy package (`/var/lib/caddy`).

## 4. Install

```sh
cargo install iroh-relay --version =1.7.0 --features server --locked --root ./out
sudo useradd --system --no-create-home --shell /usr/sbin/nologin iroh-relay
sudo install -m 755 out/bin/iroh-relay /usr/local/bin/iroh-relay
sudo install -d -m 750 -g iroh-relay /etc/iroh-relay
sudo install -m 644 relay.toml /etc/iroh-relay/relay.toml
sudo install -d /usr/local/lib/iroh-relay
sudo install -m 755 sync-cert.sh budget.sh /usr/local/lib/iroh-relay/
sudo install -m 644 *.service *.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl start iroh-relay-cert.service
sudo systemctl enable --now iroh-relay.service iroh-relay-cert.timer iroh-relay-budget.timer
```

Check it:

```sh
curl -i https://relay.yourdomain.org/ping     # 200
systemctl status iroh-relay
```

## 5. Limits

The relay is open: anyone who knows its address can use it.

- **Speed:** `bytes_per_second` in `relay.toml` limits each client connection
  (2 MB/s here). iroh-relay 1.7.0 itself has no limit per address or in total.
- **Monthly traffic:** `budget.sh` stops the relay after 500 GB sent in a
  calendar month and starts it in the next one. Set `LIMIT_BYTES` in
  `iroh-relay-budget.service` to change it; `LIMIT_BYTES=0` only counts and
  never stops. It samples once a minute, so it can overshoot by a minute of
  traffic. Its state file also holds the total since the count began (`all`
  and `since`), for the whole server.
- **Per address (optional):** `limit.nft` allows each address 50 connections
  on 443/tcp and 100 GB a day; above that the address is slowed to 200 kB/s
  until a day has passed. It keeps the addresses in memory only. To use it:

  ```sh
  sudo install -m 644 limit.nft /etc/iroh-relay/limit.nft
  sudo systemctl enable --now iroh-relay-limit.service
  ```
- **Connections:** `LimitNOFILE` in the service file caps them, `MemoryMax` and
  `CPUQuota` cap the rest.

The unit logs warnings and errors only (`RUST_LOG=warn`). The relay never sees
file names or contents. Short endpoint ids can appear in error messages.

## 6. Use it with srsendd

```sh
srsendd send --relay https://relay.yourdomain.org/ photos/
srsendd recv --relay https://relay.yourdomain.org/ <ticket>
```

The ticket carries the sender's relay. Give `--relay` to `recv` too, so that the
receiver does not use the srsendd relays. With `--relay` there is no fallback to
other relays.

## Updating

Use the same iroh version as srsendd (see `Cargo.toml`). Keep the old binary:

```sh
cargo install iroh-relay --version =X.Y.Z --features server --locked --root ./out
sudo cp /usr/local/bin/iroh-relay /usr/local/bin/iroh-relay.old
sudo install -m 755 out/bin/iroh-relay /usr/local/bin/iroh-relay
sudo systemctl restart iroh-relay
```

To go back, copy `iroh-relay.old` over it and restart.
