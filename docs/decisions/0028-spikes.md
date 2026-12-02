# 0028 How validation spikes are run

Status: accepted, 2026-12-02

## Context

Phase 1 retires the biggest unknowns with spikes. Spike code is thrown away, and only the findings are kept, as decision records. The code still has to run on all three platforms, because platform differences are often the unknown being tested, and someone checking a finding later should be able to see what was run.

## Decision

- **Each spike lives on its own `spike/` branch, under a `spikes/` folder,** opened as a draft pull request so CI can run it on Linux, macOS, and Windows. A spike brings its own workflow on its branch to do that.
- **Spike branches never merge.** The conventions check fails on any `spike/` branch with a message saying so, which keeps the required checks for `main` from ever passing. The pull request is closed once the finding has landed.
- **The finding lands on `main` as a decision record,** from a `docs/` branch. It records what was tested, the measurements, and a go, change, or stop decision. It links to the closed spike pull request, so the code stays inspectable.
- **Strict checks skip `spikes/`.** The linter, the formatter, and the Cargo workspace leave spike code alone. Throwaway code is not held to production standards, which is the point of a spike. The rest of the repository is still fully checked on a spike branch.

## Alternatives rejected

- **Local spikes only.** No closed pull requests, but nothing runs on Windows or Linux, and nobody can reproduce a finding.
- **A spikes folder on `main`.** Reproducible, but throwaway code would go through every strict check and review, and would have to be removed again.

## Revisit when

A spike's code turns out to be worth keeping. It is then rewritten properly on a `feat/` branch rather than merged as is.
