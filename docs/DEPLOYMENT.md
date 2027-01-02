# Running it for others

## From your own computer

No server, no domain, no open ports. Install `cloudflared`, then start `otm` with a tunnel:

```sh
winget install Cloudflare.cloudflared    # macOS: brew install cloudflared
otm --tunnel
```

It prints an address like `https://calm-blue-sky.trycloudflare.com`. Send people a meeting link from there. The address changes with every start and works as long as `otm` runs. Anyone who has it can start meetings on your key, so set `OTM_CREATE_KEY`.

**What goes where.** The tunnel carries the app, chat and captions. Cloudflare does not pass audio and video through it, so those travel directly between each guest and your router. `otm` asks a STUN server for your public address and opens the way for each guest who arrives. This works with most home routers. Your guests can see your public address, as in any direct call.

**When the start says "no way through found"**, or a guest reads that sound and pictures cannot get through, forward port 3478 (UDP) to your computer in your router. If your provider shares one address among many customers, as mobile networks do, that is not possible either, and you need a server.

**An address that stays.** Make a tunnel in the Cloudflare dashboard, point its public hostname at `http://localhost:8080`, and set its token as `OTM_TUNNEL_TOKEN`. If you run `cloudflared` yourself, or use another tunnel, set only `OTM_STUN=stun.cloudflare.com:3478`.

The Docker image does not contain `cloudflared`, so run the plain binary for this.

## On your Tailscale network

For your own devices, or a team that uses [Tailscale](https://tailscale.com). Nobody else can open the address, and no port has to be opened. Install Tailscale on this computer and on the others, sign in, then:

```sh
otm --tailscale
```

It prints an address like `https://laptop.example.ts.net`, with a real certificate, so cameras work on phones too. It works as long as `otm` runs.

The first time, Tailscale asks the owner of the network to allow this. `otm` prints the page for it, waits, and goes on by itself. With the permission come HTTPS certificates, and the names of computers that have one appear in the public certificate logs.

If a browser cannot find the address (`DNS_PROBE_POSSIBLE`), it asks its own DNS provider, which does not know your private network. In Brave, Chrome and Edge, turn off "Use secure DNS" in the security settings, or let it use the provider of the operating system.

For a nicer address, rename the computer on the [Machines](https://console.tailscale.com/admin/machines) page and pick a name like `cat-crocodile.ts.net` on the [DNS](https://console.tailscale.com/admin/dns) page. Old links stop working then. The `.ts.net` at the end stays, because the certificate belongs to it.

Everything stays inside Tailscale: the app through `tailscale serve`, and sound and pictures directly between the devices. Add `--tunnel` to let in guests from outside at the same time.

## On a server

You need a machine with a public address and a domain that points at it. The server is one file, so any small VPS will do.

Open these ports:

| Port | For |
| --- | --- |
| 443 TCP | The app, and the check that issues the certificate |
| 80 TCP | Sends visitors on to HTTPS |
| 3478 UDP | Audio and video |
| 3478 TCP | Audio and video for networks that block UDP |

### With Docker

```sh
curl -O https://raw.githubusercontent.com/emreocell/Open-Translate-Meet/main/compose.server.yaml
curl -o otm.env https://raw.githubusercontent.com/emreocell/Open-Translate-Meet/main/otm.env.example
nano otm.env     # OTM_DOMAIN, GEMINI_API_KEY and OTM_CREATE_KEY
docker compose -f compose.server.yaml up -d
```

### With systemd

Put the binary into `/usr/local/bin/otm`, your settings into `/etc/otm.env`, and this into `/etc/systemd/system/otm.service`:

```ini
[Unit]
Description=Open Translate Meet
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/otm
Environment=OTM_CONFIG=/dev/null OTM_DATA_DIR=/var/lib/otm
EnvironmentFile=/etc/otm.env
DynamicUser=yes
StateDirectory=otm
AmbientCapabilities=CAP_NET_BIND_SERVICE
ProtectSystem=strict
ProtectHome=yes
NoNewPrivileges=yes
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```sh
chmod 600 /etc/otm.env
systemctl enable --now otm
```

### Behind your own web server

If nginx or Caddy already holds port 443, leave `OTM_DOMAIN` empty, keep `otm` on a local port, and forward to it. Audio and video still go straight to port 3478, so set the public address:

```sh
OTM_LISTEN=127.0.0.1:8080
OTM_PUBLIC_IP=203.0.113.7
OTM_TRUST_PROXY=true
```

Caddy needs one line, `meet.example.com { reverse_proxy 127.0.0.1:8080 }`. With nginx, pass WebSockets on:

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_read_timeout 1h;
    proxy_buffering off;
    client_max_body_size 11m;
}
```

The last line lets files in the chat through, which can have 10 MB. Without it nginx stops at 1 MB. Caddy and Cloudflare need nothing.

## On your own network

Browsers only allow cameras on HTTPS or `localhost`. To try it with a phone, run `otm --self-signed` and open the address it prints. The browser warns about the certificate once.

Windows asks whether `otm` may use the network when it starts for the first time. Meetings on the same computer work either way, but other devices need a yes. Windows does not ask twice: if you said no, remove the two `otm` entries under *Windows Defender Firewall, Advanced settings, Inbound Rules*, and start it again.

## When people join but see and hear nothing

The web page works over port 443, while media needs port 3478. Check in this order:

1. The firewall of the server **and** the one in your provider's panel let 3478 in, UDP and TCP.
2. `otm` prints a media address when it starts. If that is a private one, such as `10.x` or `172.17.x`, set `OTM_PUBLIC_IP`.
3. Some company networks only allow port 443. Media can use it on a second address, with `OTM_MEDIA_PORT=443`.
4. Only Firefox is affected, on your own computer: it makes no media connection to `127.0.0.1`. Set `OTM_PUBLIC_IP` to the address your computer has in its network.

## Updates

Replace the binary or pull the image, and restart. People in a meeting reconnect by themselves.
