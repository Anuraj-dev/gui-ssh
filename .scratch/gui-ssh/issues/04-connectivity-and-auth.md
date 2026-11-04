# Reaching the machine and authenticating, SSH-style

Type: research
Status: resolved
Blocked by: —

## Question

How do existing tools reach a remote machine's desktop securely, including behind NAT/campus networks, and what auth model fits "SSH but GUI"? Cover: tunnelling VNC/WebSocket over SSH port-forward, Tailscale/Headscale/WireGuard, WebRTC with STUN/TURN (coturn), Cloudflare Tunnel (note: Raja's campus ISP intermittently blocks Cloudflare), relay servers (RustDesk hbbs/hbbr), Guacamole's auth, reusing SSH keys for auth, token-based session URLs. How do the stacks in ticket 01 expose themselves (bind localhost + tunnel vs public)? What's the least-infrastructure route for one user with a few machines?

## Answer

Findings: [research/04-connectivity-and-auth.md](../research/04-connectivity-and-auth.md).
Least-infra route for one user: private overlay (Tailscale, or Headscale/WireGuard to avoid a vendor) or `ssh -L` to a localhost-bound viewer — reuses SSH keys, no public port, no app auth; agents reach the same TCP endpoint. Public exposure forces real auth + a VPS. WebSocket stacks (noVNC/Guacamole) survive UDP-hostile networks; WebRTC stacks need TURN or tcpmux. Cloudflare Tunnel unreliable on Raja's campus. Unverified: Selkies/KasmVNC exposure details, Tailscale reachability on campus.
