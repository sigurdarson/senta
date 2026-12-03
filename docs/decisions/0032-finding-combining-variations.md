# 0032 Finding: combining parts of two variations

Status: accepted, 2026-12-03. Phase 1, spike 4. Verdict: **go, with the judgement calls made visible.**

## Question

When a person says "take this part from one variation, and keep the rest of the other", how often does an agent produce the result they meant?

## What was tested

Ten pairs were made across both fixtures. They covered the five aspects a pick can name: structure, style, copy, layout, and behaviour. For each pair:

1. Two agents each made one variation from a stated intent, in an isolated copy.
2. A pick named the base variation, the part to take from the other, and its aspect.
3. A fresh agent that had seen neither variation did the combining. It was given the pick, both variations' exact changes from their shared starting point, and a copy with the base already applied. This is the context Phase 7 plans to provide.
4. Every result was built and captured, and the two behaviour pairs were also captured after clicking.
5. The author judged each combined result against its pick on a review sheet.

The material is in pull request #34, which is closed and was never merged (0028).

## Results

- **All ten combined results were judged correct.**
- Every variation and every combination built.
- In five of the ten pairs, both variations had changed the same file, so the combination had to reconcile edits rather than only apply them. All five were correct.
- Each combination took an agent 17 to 34 seconds.

## Findings

- **With the right context, combining works on small, single-aspect picks.** The pick named the base and the aspect, and the agent had both variations' changes from their shared starting point. That was enough every time.
- **Half the combinations needed a judgement call, and the agents made them unasked.** One invented wording that neither variation had, to keep a label accurate. One changed colours beyond the pick so they stayed readable on a dark theme. One kept a layout exactly as built, though it looked unbalanced with the base's extra content. One left the browser title out of step with a new heading. The author accepted every call. The tool must still show the person these decisions, not hide them. Phase 7 should report each judgement call next to the result, and let the person reverse it.
- **Variations themselves go beyond their intent.** One renamed a label, and another changed the environment example file. A pick takes a variation's change as it is, so the provenance of every part matters (Phase 7's record of where each part came from).
- **Hard-coded values cause style picks to clash.** Colours written as raw values, not design tokens, were where combined styles looked wrong or needed fixing. This supports Phase 6's preference for design tokens.
- **Screenshots are enough to judge looks, not behaviour.** The behaviour pairs needed a capture after interacting. Verification in Phase 7 must exercise behaviour, not only compare pictures.

## Decision

Go. Phase 7 builds combining on these points:

- A pick that names the base variation and the aspect.
- Each variation's changes from the shared starting point.
- A plan shown to the person before anything is generated.
- A result that lists every judgement call next to it, each reversible.
- Verification that covers behaviour as well as appearance.

These ten pairs become the first entries in Phase 7's evaluation set.

## Limits

This was the easy end of the problem. The fixtures are small, each pick named one aspect, and picks were described in words rather than by selecting an element on screen, so element identity was not tested. One person judged the results. The evaluation set must add harder cases:

- picks across several aspects
- a structure that depends on behaviour
- edits that conflict on the same lines
- larger applications
- parts taken from more than two variations

## Revisit when

The harder cases in the evaluation set fail often, or people regularly reverse the agent's judgement calls.
