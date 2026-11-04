# 04 - Connectivity and auth (research note, 2026-11-04)

Facts and trade-offs only; no final pick. "[unverified]" = not confirmed from a fetched primary page.
Cloudflare-block column is an inference from the mechanism (Raja's ISP blocks 104.16/12 and Vercel), not tested.

## Options table

| Option | NAT traversal | Infra needed | Cost | Latency impact | Auth model | Works if Cloudflare blocked? |
|---|---|---|---|---|---|---|
| SSH -L / ProxyJump to localhost-bound viewer | None; needs reachable sshd (public IP, port-forward, or a jump host) | sshd on target; a reachable jump host if target is behind NAT | Free | Extra TCP-over-TCP hop; no relay unless jump host | SSH keys / certs (existing) | Yes (no CF involvement) |
| Tailscale | Direct UDP via NAT traversal; falls back to DERP relay over HTTPS; peer relays possible | Tailscale account + client on each machine | Free tier exists [unverified: limits not on fetched page] | Direct = low; DERP relayed is slower, lower throughput (example pings 50-280 ms relayed vs 35-130 ms direct) | IdP login per device; Tailscale SSH uses node keys + ACLs, optional "check" re-auth (12h default) | Likely yes: control/DERP are Tailscale hosts, not Cloudflare [unverified which CDNs they sit on] |
| Headscale (self-hosted control) | Same client behavior as Tailscale | A public server for control plane (and DERP) [requirements page not fetched] | VPS cost | Same as Tailscale; relays depend on your DERP | Same node-key model; single tailnet only (fits personal use) | Yes if server host/IP is not blocked |
| Plain WireGuard | None built in; one side needs a reachable endpoint; NAT side needs PersistentKeepalive (25 s suggested) | A public-IP peer as hub for NATed machines | VPS or open port | Low direct; hub hop if routed via hub | Static public keys per peer | Yes (UDP; but campus may filter UDP [unverified]) |
| WebRTC + STUN/TURN (coturn) | ICE: direct via STUN, TURN relay for symmetric NAT | Signaling channel (app-defined) + coturn on public host | VPS | Direct = lowest; TURN relay adds overhead | Signaling auth is yours; coturn long-term or time-limited REST creds (HMAC secret) | Yes if coturn/signaling not on CF |
| Cloudflare Tunnel (cloudflared) | Outbound-only from target; no inbound ports | Cloudflare account/domain + cloudflared | Free-tier availability [unverified] | Always via nearest CF PoP | Cloudflare Access [not on fetched page]; connector credentials for origin | No / unreliable: viewer path goes through CF edge which the ISP intermittently blocks |
| RustDesk self-host (hbbs/hbbr) | Hole punching via hbbs; hbbr relays on failure | VPS running hbbs+hbbr (TCP 21115-21117 min, UDP 21116) | VPS | Direct usually; relay if punch fails | Device ID + server key [key details not on fetched page] | Yes (own VPS); also usable over WSS on 443 only, but then no direct P2P |
| Reverse SSH tunnel (target -> VPS, `ssh -R`) | Target dials out; works behind NAT | Small public VPS with sshd | VPS | One relay hop | SSH keys | Yes if VPS IP is reachable |

## How streaming stacks expect to be exposed

- noVNC: static web client plus a WebSocket proxy to the VNC server; connection target set via `path` URL, optional `password`; settings can go in the URL fragment, which is not sent to the server (EMBEDDING.md). websockify can serve the web dir itself (`--web`), supports `--cert/--key` for wss, and a `token` URL parameter selects a pre-configured target via `--token-plugin` (websockify README). Bind-address option not documented on the fetched page. Typical pattern: VNC on localhost, websockify in front, TLS or tunnel in front of that.
- Guacamole: server-side gateway (guacd + Java webapp) so browser never speaks VNC/RDP/SSH; auth via extensions: JDBC DB (recommended; adds groups, sharing links, admin UI), TOTP, OpenID Connect, HTTP header auth, LDAP (guacamole docs, jdbc-auth page; details of each not fetched). Built-in user-mapping file [not confirmed on fetched page]. Exposed as one HTTPS web app, so one port to tunnel.
- Neko: WebRTC. Needs UDP ports: `epr` range (one port per connection, all must be open) or `tcpmux` single TCP/UDP port as fallback for UDP-blocking networks; `nat1to1` for a single public IP; ICE servers (STUN/TURN) split into frontend/backend; coturn example needs 3478/tcp + UDP range (neko docs webrtc config). Neko's own auth (user/admin passwords) not confirmed from fetched pages.
- Selkies (GStreamer WebRTC): [unverified] docs fetch returned only a redirect. Commonly documented as needing a TURN server and HTTPS, but not confirmed here.
- KasmVNC: [unverified] fetched overview lacked port/auth detail. Check installed-version docs (docs.kasmvnc.com says docs are version-matched).
- General: WebRTC spec does not define signaling; app must supply it (MDN). TURN is needed behind symmetric NAT (MDN). So WebRTC stacks add a UDP/TURN requirement that WebSocket (noVNC/Guac) stacks do not.

## Auth building blocks

- SSH-key reuse: ssh(1) port forwards (`LocalForward`, `ProxyJump`, `ExitOnForwardFailure=yes` to fail loudly) give SSH-grade auth with zero new auth code; `LocalForward` binds per `GatewayPorts` unless `localhost` is given (OpenBSD ssh_config man page).
- Tailscale SSH: no user-managed keys; ACL `accept`/`check` rules; policy removal ends sessions within seconds; does not touch `authorized_keys` (Tailscale KB 1193).
- Time-limited tokens: coturn REST scheme (username `timestamp:user`, HMAC password) is a ready model for expiring credentials (coturn README.turnserver). noVNC/websockify `token` param selects target only [no auth guarantee stated]; token-based session URL auth would be custom.
- Cloudflare Access / Guacamole OIDC/TOTP: external identity options, not needed for single user if network layer is already private.

## Least-infrastructure route for one user (facts, not a pick)

1. Machines all reachable on a private overlay (Tailscale: no server to run; or WireGuard/Headscale if avoiding a vendor). Bind the viewer (noVNC/KasmVNC/etc.) to the overlay address or localhost only; no public port, no TLS cert dance beyond what the viewer needs.
2. If no overlay is desired: `ssh -L` (or ProxyJump) to a localhost-bound viewer; reuses existing keys; only requires sshd reachability. A NATed target needs a reverse tunnel to a tiny VPS.
3. WebSocket-based viewers (noVNC, Guacamole) survive UDP-hostile networks; WebRTC viewers need TURN or tcpmux fallback.
4. Avoid Cloudflare Tunnel as the only path given the observed ISP blocking; at most a secondary path.
5. A browser-only, no-client path (e.g. open a URL on a locked-down campus PC) needs a public HTTPS endpoint, which forces a VPS/reverse proxy or a tunnel provider; overlay/SSH routes need a client or SSH-capable browser host.

## Implications

1. Agents can use the same route: SSH forwards and tailnet addresses are plain TCP endpoints, so a coding agent can reach the viewer/API without a browser auth flow.
2. Pick transport by failure mode: if campus filters UDP, WebSocket-over-TCP stacks (noVNC/Guacamole) or Neko `tcpmux` is safer than pure WebRTC.
3. Public exposure forces real auth work (Guacamole DB/OIDC, TLS, tokens); private overlay/SSH defers auth to the network layer.
4. DERP/TURN relays cost latency and throughput; direct paths matter for interactive desktops. Test on the actual campus network.
5. Cloudflare-based options are least reliable for Raja specifically; Tailscale/own-VPS paths avoid that dependency (verify Tailscale control plane also reachable on campus: not tested).

## Sources

- Tailscale connection types: https://tailscale.com/kb/1257/connection-types
- Tailscale SSH: https://tailscale.com/kb/1193/tailscale-ssh
- Headscale: https://headscale.net/stable/
- WireGuard quickstart: https://www.wireguard.com/quickstart/
- MDN WebRTC protocols: https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Protocols
- coturn README: https://github.com/coturn/coturn/blob/master/README.turnserver
- Cloudflare Tunnel: https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/
- RustDesk self-host: https://rustdesk.com/docs/en/self-host/
- Guacamole JDBC auth: https://guacamole.apache.org/doc/gug/jdbc-auth.html
- noVNC embedding: https://github.com/novnc/noVNC/blob/master/docs/EMBEDDING.md
- websockify: https://github.com/novnc/websockify
- Neko WebRTC config: https://neko.m1k1o.net/docs/v3/configuration/webrtc
- OpenSSH ssh_config: https://man.openbsd.org/ssh_config
- Not retrieved: Selkies docs (https://docs.selkies.io/latest/start), KasmVNC details (https://docs.kasmvnc.com/)
