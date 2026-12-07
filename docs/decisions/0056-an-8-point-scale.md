# 0056 An 8-point scale

Status: accepted, 2026-12-07

## Context

The first design pass (0055) grew its sizes one by one: about forty different pixel values and eleven type sizes, with bars of 36 and 40, rows of 30 and 32, and buttons of 26 and 28. The person asked for consistent spacing on an 8-point scale.

## Decision

- **Every size is named once, as a token at the top of the stylesheet, and everything else uses the tokens.** Spacing is 4, 8, 16, 24, 32 or 40 pixels: whole steps of 8, and a half step of 4 for tight insides. Bars are 40 high. Every action, menu item, input and switch is 28 high, on the half step, as the person asked on 2026-12-07: buttons, icon buttons, tabs, the sidebar's rows, fold buttons, and items in menus alike, with no smaller variant. Corners are 4, 8 or 16. Columns are 272 and 384 wide, and reading width is 760.
- **Type is its own small scale:** five sizes (11, 12, 13, 15 and 20) on lines of 16, 20 or 24 pixels, so text sits on the half step.
- **Icons come in two sizes, 16 and 12,** held there by their type in the code.
- **Raw sizes below the tokens are only hairlines and strokes,** of 1 or 2 pixels. A check reads the stylesheet and fails if any other raw size, or a token off the scale, appears; controls and lines may sit on the half step, other tokens on whole steps of 8.

## Alternatives rejected

- **A strict 8-only scale, without the half step.** Small controls and tight gaps inside rows would have to be 8 apart from everything, which looks loose next to 13-pixel text.
- **A design-token tool or a styling library.** CSS variables and one small check do the job without a dependency.

## Revisit when

A part of the interface needs a size the scale does not have, which should then be added as a token, or the type scale proves too small.
