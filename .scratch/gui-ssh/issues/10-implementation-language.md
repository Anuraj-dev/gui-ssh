# Pick gui-ssh's implementation language

Type: research
Status: claimed
Blocked by: —

## Question

Which language(s) best fit gui-ssh's components — a target-side daemon (screen capture, input injection, streaming to a browser, MCP server for agents), a browser viewer web page, and a small client/CLI — weighing Rust, TypeScript (Node/Bun/Deno), Go, and Python? Evidence wanted: maturity of official/major MCP SDKs per language; RFB/VNC, WebRTC, PipeWire/portal (D-Bus), libei, and uinput bindings; single-binary distribution to Fedora; how the leading projects in the earlier research are built; prototype speed vs long-term robustness. Facts and trade-offs; the pick is made in the architecture grilling.
