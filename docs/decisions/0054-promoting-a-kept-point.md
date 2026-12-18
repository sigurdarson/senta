# 0054 Promoting a kept point

Status: accepted, 2026-12-05

## Context

Only promotion produces a pull request, and only the promoted variation goes through code review. A person marks points worth keeping (0053). Promotion is the one place the tool writes to the person's own repository, so it must do so the person's way and leave nothing else behind.

## Decision

- **The daemon promotes, deterministically, through the person's own tools** (decided with the person on 2026-12-05): git for the branch and the push, and the GitHub command-line tool they are already signed in to for the pull request. The tool stores no GitHub credentials of its own.
- **Only a kept point can be promoted.** Its files become one commit on top of the commit the session's copy was made at, so reviewers see one change against the project's own history, not the snapshots in between. The commit is made as the person, with their name and email, and their signing if they sign commits. Its message is the pull request's title and description.
- **The branch is named after the person's GitHub login and the kept point's name,** such as `someone/header-looks-right`, with a number added if that name is taken in the project or on its remote. A branch is only ever created, never moved. The interface still says "promote" and "pull request", never "branch" or "merge", except to name where it was pushed.
- **The push runs the repository's own hooks,** as any push would, and is never told to skip them. If it fails, the branch is removed again, so nothing is left in the project.
- **The pull request asks to merge into the branch the session started from,** when the remote has it, and otherwise into the remote's default branch. Its address is recorded with the kept point, so the interface can link to it after restarts. If the push worked but the pull request could not be opened, the branch is recorded and the person is told.
- **Tests use a local bare repository as the remote and a stand-in for the GitHub tool,** so promotion is tested end to end without the network. A command-line option lets the daemon use the stand-in.

## Alternatives rejected

- **Asking the session's agent to commit, push and open the pull request,** as the person's Ember layout for Herdr does. It follows each repository's conventions more closely, but depends on the agent and on its permission to run commands, and cannot be tested deterministically. It can come later for writing the pull request's description.
- **The GitHub API with a token the tool stores.** It needs credentials of its own, which is more to keep secret.
- **Pushing the snapshots as they are.** Reviewers would see every turn, including undone ones.

## Revisit when

A repository needs its pull requests written to a template or style the person cannot easily follow by hand, a host other than GitHub is wanted, or people want to update a promotion rather than open a new one.
