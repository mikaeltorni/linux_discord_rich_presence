# How Discord activity numbers are counted

Details behind the card shown by [Linux Discord Rich Presence](../README.md). ACC means Linux Agent Command Center.

## Without ACC

The card shows Codex tokens over a rolling 24 hours, read by the token counter from your Codex homes. With zero tokens, the card is cleared.

## With ACC

The card is cleared when ACC reports no running agents.

### Running agents

The daemon reads the full session list in `agent_status_snapshot.json`, including sessions without a linked note. Older snapshots can supply the note index or status bar count instead.

A `RUNNING` agent counts when ACC marks it `active_turn` or `run_active`, even while the dashboard says "Awaiting plan" or "Estimating time". A valid remaining-time estimate also counts. Queued and finished agents do not.

### Tokens

The count covers all agents that ACC tracks, including Vibe, Codex and Antigravity. The daemon reads `daily_token_usage.json`, then the totals in `daily_activity.json`. It uses the Codex counter only when both are missing or zero, so `DRP_CODEX_HOMES` affects only that case.

Like the ACC dashboard heading, this number adds both UTC dates touched by the last 24 hours. It can be higher than one day's total.

### Commits

The daemon shows the `commits_24h` value from `daily_activity.json`, which ACC refreshes about every five minutes. If it is missing or more than six minutes old, the daemon asks the token counter directly, using the snapshot's `commit_roots` or, with older trackers, the project map.

The counter covers the last 86,400 seconds and counts:

- unique commits on all local branches and the current `HEAD`, pushed or not
- commits authored or committed with your configured Git email, by committer time
- merge commits
- work outside agent sessions

Automatic notes syncs are left out unless the notes repository is a tracked project. If neither source works, commits are estimated from daily totals. To upgrade an old counter, run `bash install.sh --select token_counter` in its checkout.

### Runtime and favourite model

Runtime uses ACC's time tracker or sampled agent seconds. Daily estimates include only the matching share of the previous day. The favourite model can include its reasoning effort. Any "free" marker in the model name is removed.

## Privacy

Project and repository names, paths, agent identities, star data and credentials are never part of the card.
