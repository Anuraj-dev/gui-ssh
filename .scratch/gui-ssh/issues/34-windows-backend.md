# Windows backend: spike, then backend (P2)

Type: task (spike first; real-host gate on Raja's Windows PC)
Status: open
Blocked by: 32

## Question

Spike (about 2 days): from this machine over SSH, capture one frame (DXGI Desktop Duplication) and move the mouse (`SendInput`) on Raja's Windows PC. Then build the backend: Desktop Duplication, `SendInput`, UI Automation for named controls (agent-first), Win32 clipboard, window enumeration. The daemon runs in the interactive user session (session 0 cannot capture). Transport is Windows' OpenSSH Server plus `ssh -L`, as on Linux.

Open points for the spike: how to build the binary (cargo-xwin cross-compile from Linux vs building on the PC); behaviour on UAC prompts, lock screen and RDP disconnect (research 03 marks these unverified); whether a private screen is possible (likely needs a virtual display driver; undecided).

Done when: conformance suite (32) passes on the real PC; UAC/lock-screen states return a clear Agent error, never a blank frame. The PC is a real session: Claude asks Raja before each test run and takes over only with his go-ahead.

Needs from Raja when the spike starts: Windows version/edition, OpenSSH Server enabled (admin step he runs), a reachable address (LAN or Tailscale), the PC logged in and awake.

## Answer

—
