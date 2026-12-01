# 0005 A browser client can connect to any daemon

Status: accepted, 2026-12-01

## Context

Designers and other teammates often join through a colleague. Asking them to install a desktop tool and prepare an environment before they can look at anything stops most of them.

## Decision

A browser client can connect to any daemon, local or remote. Guests take part in a room through it without installing anything.

## Alternatives rejected

- Desktop only. Simpler, but excludes the second audience at the moment they arrive.
- Screen sharing or recorded previews. Guests could watch but not comment on, prompt, or adjust the running interface.

## Revisit when

Security review shows that exposing a daemon to browsers cannot be made safe at a reasonable cost, or guests mostly arrive with the desktop tool already installed.
