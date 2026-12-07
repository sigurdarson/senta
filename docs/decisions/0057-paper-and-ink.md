# 0057 Paper and ink, light and dark

Status: accepted, 2026-12-07

## Context

The first design pass took Ember's dark palette as fixed hex values (0055), with names such as background, chrome, popover and raised that mixed roles with shades. The person gave a direction for colour tokens: paper, ink, a dimmer ink, and two surfaces, each for a light and a dark theme, in OKLCH.

## Decision

- **Five colours carry the look, as the person set them:** paper is the page, surface and a lower surface sit on it, ink is text, and dimmer ink is secondary text. The light and dark values are theirs.
- **Meaning keeps its own four colours,** in OKLCH for each theme: warm for what is in progress, which is also the accent; yellow for what needs attention; green for done; red for what failed.
- **Every other colour is mixed from these:** faint ink, rules and stronger rules, hover and selected fills. So one change to paper or ink carries through, and both themes stay in step.
- **The window follows the system** between light and dark, the terminal recolours itself while open, and the window's own background matches the paper so it never flashes the other theme.
- **Colours are named once, in the stylesheet's token blocks.** A check fails on any raw colour elsewhere in the stylesheet, and on any token the dark theme sets that the light one lacks.
- **The terminal reads the tokens through the browser,** which turns them into plain colours xterm.js can use, so it needs no colours of its own.

## Alternatives rejected

- **Dark only, as Ember is.** The person's direction includes a light theme.
- **A theme switch in the app.** Following the system is enough for now and keeps the page free of state of its own.
- **Hex values.** OKLCH keeps lightness even across hues, which is what makes mixing from paper and ink work.

## Revisit when

People want to choose a theme apart from the system, or a colour needs a role the mixes do not cover.
