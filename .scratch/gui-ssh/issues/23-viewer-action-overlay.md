# Show the Agent's actions in the Viewer

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

Trust is the product: the human should see where the Agent clicks and what it types. Server broadcasts each Agent action (normalized coordinates, label, refused flag); the Viewer draws fading ripples/drag lines/labels that never intercept input, plus a collapsible log of the last 50 actions. Done when Raja can follow an Agent run on the Target from the Viewer alone.

## Answer

Merged in PR #16 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
