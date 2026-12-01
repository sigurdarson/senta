# 0018 Open source under the MIT license

Status: accepted, 2026-12-01

## Context

The plan described a free local tier and paid team and cloud tiers. The project is now open source instead, and free. Charging may come later, and only for hosted cloud environments. Once code is published under an open license, that grant cannot be taken back for the published code, so the choice of license is hard to reverse.

## Decision

- The whole repository is open source under the MIT license, with copyright held by Gunnar Sigurðarson.
- Contributions are accepted under the same license, with no contributor agreement.
- Security reports go through GitHub's private vulnerability reporting.
- There is no separate code of conduct for now. Moderation follows GitHub's own community guidelines, which apply on the platform anyway.
- The team tier is free. If cloud environments are charged for later, the hosted service is what is sold. The daemon it runs stays the same open-source daemon (see 0004).

## Alternatives rejected

- **Apache 2.0.** Adds an explicit patent grant, but it is longer and has more conditions for people who redistribute. MIT matches the goal of the widest use with the least friction.
- **A copyleft license such as AGPL.** It would stop a competitor from offering a closed hosted version. It would also put off companies who would otherwise adopt the tool, and it conflicts with the aim of being as easy to use and build on as possible.
- **Source-available licenses with delayed opening.** They are not open source and would undermine trust with the people we want to contribute.
- **A contributor agreement.** It would keep the option to relicense, but it adds friction for every contributor. MIT already allows a closed hosted service on top of the code.
- **Staying closed.** It keeps every commercial option open, but gives up early users, contributors, and trust in a tool that runs agents on people's own code.

## Consequences

- Anyone, including larger competitors, may use, change, and sell the code. The plan's timing risk now includes them taking our work directly. Our answer is still to move quickly on hands-on adjustment and combining across variations.
- Everything in the repository is public, including the plan and these records. Nothing private or internal is written here.

## Revisit when

A hosted cloud service is about to be built and its terms need deciding. New releases could then move to a different license, but code already published under MIT stays available under MIT.

Add a code of conduct when the project has regular outside contributors or a community space beyond GitHub, or after the first conduct problem GitHub's guidelines do not cover.
