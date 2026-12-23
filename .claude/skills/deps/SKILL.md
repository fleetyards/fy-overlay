---
name: deps
description: Triages the open Dependabot PR queue — classifies each bump, checks CI, Tauri version parity and coupled packages, merges the safe ones and reports what needs a human decision
---

# Deps Skill

Works through the open Dependabot pull requests on `fleetyards/fy-overlay`. Merges patch and minor bumps whose CI is green, and stops with a recommendation for everything else.

## When to Use

- "triage the deps", "deal with the dependabot PRs", "merge the safe dependency updates"
- Dependabot runs **weekly** here, for `npm` (`/`), `cargo` (`/src-tauri`) and `github-actions`.

## Repo facts

- Labels are Dependabot's defaults: `dependencies` plus `javascript`, `rust` or `github_actions` (underscore).
- Groups in `.github/dependabot.yml`:
  - `npm` and `cargo` hold minor and patch updates only. Majors, including 0.x minors, arrive as individual PRs.
  - `tauri` exists once for npm and once for cargo, and `actions` covers all actions. These match by name only, so they **can contain majors**.
- `main` is protected by a **ruleset** with one required check, `test`, which sums up `build (windows-latest)` and `build (ubuntu-22.04)`. The classic `branches/main/protection` API does not show it; query `repos/fleetyards/fy-overlay/rules/branches/main` instead.
- `main` has a **merge queue** (squash). Auto-merge is **disabled**. Branches are **not** deleted on merge.
- PR CI runs `pnpm build` and `cargo test --locked`. It does **not** run `tauri build`; only the Release workflow does. See Gate C.
- PR titles are conventional commits and become the squash subject, which release-please reads. Never rewrite the title on merge.

---

## Workflow

### 1. Pull the queue

```bash
gh pr list --repo fleetyards/fy-overlay --label dependencies --limit 50 \
  --json number,title,mergeStateStatus \
  --jq '.[] | "\(.number)\t\(.mergeStateStatus)\t\(.title)"'
```

If the queue is empty, say so and stop.

### 2. Classify each PR

For a single package, parse `bump <name> from <old> to <new>` out of the title:

| Condition | Class |
|-----------|-------|
| `old.major != new.major` | **major** |
| `old.major == 0` and `old.minor != new.minor` | **major** (0.x minors are breaking) |
| `old.minor != new.minor` | minor |
| otherwise | patch |

A grouped PR usually has no versions in its title. Read them from the body and classify the PR by its **highest** bump:

```bash
gh pr view <number> --repo fleetyards/fy-overlay --json body --jq .body | grep -E '^(Bumps|Updates) '
```

### 3. Run the safety gates

A PR is **safe to merge** only if every gate passes.

#### Gate A — bump class is patch or minor

Majors go to the report for a human, even with green CI.

#### Gate B — CI is green

A check that never reported has not passed, so this also asserts that the three checks are present:

```bash
gh pr view <number> --repo fleetyards/fy-overlay --json statusCheckRollup --jq '
  ["build (windows-latest)", "build (ubuntu-22.04)", "test"] as $required
  | [.statusCheckRollup[] | {n: (.name // .context), s: ([.conclusion, .state, .status] | map(select(. != null and . != "")) | first)}] as $checks
  | (($required - [$checks[].n]) | map("\(.): MISSING"))
    + [$checks[] | select(.s != "SUCCESS" and .s != "SKIPPED" and .s != "NEUTRAL") | "\(.n): \(.s)"]
  | .[]'
```

Empty output means green. `MISSING`, `QUEUED` and `IN_PROGRESS` mean come back later: `test` only appears once both builds are done.

#### Gate C — Tauri's npm and Rust packages stay on the same minor version

This is the gate that matters most, and **CI will not catch it**. `tauri build` stops when `@tauri-apps/api` and the `tauri` crate, or a plugin's npm package and its crate, differ in major or minor version. A PR that breaks this is green, and the next release fails.

Run this for every PR in a `tauri` group. For an npm PR, pass its branch as `NPM_REF`; for a cargo PR, as `CARGO_REF`. The other side stays `main`:

```bash
NPM_REF=main CARGO_REF=main bash -c '
  raw() { gh api -H "Accept: application/vnd.github.raw" "repos/fleetyards/fy-overlay/contents/$1?ref=$2"; }
  raw pnpm-lock.yaml "$NPM_REF" | sed -nE "/^packages:/,/^snapshots:/s/^  .(@tauri-apps\/(api|plugin-[^@]+))@([0-9][^:]*).:$/npm   \1 \3/p"
  raw src-tauri/Cargo.lock "$CARGO_REF" | awk -F\" "/^name = \"(tauri|tauri-plugin-.*)\"/ {n=\$2; getline; print \"cargo \" n \" \" \$2}"'
```

Compare `@tauri-apps/api` with `tauri`, and `@tauri-apps/plugin-<x>` with `tauri-plugin-<x>`. Crates without an npm counterpart, like `tauri-plugin-updater`, don't matter here.

- Major and minor match → passes; patch versions may differ.
- They differ, and the open PR for the other side closes the gap → run the check with both branches set. If that matches, merge the two together (step 4).
- They differ, and no open PR closes the gap → **hold**. Name the crate or package that is behind. The Rust side can be raised with `cargo update -p tauri` in `src-tauri`; offer that, don't do it unasked.

#### Gate D — no pin undone, no coupled package left behind

Look for an **exact** version (no `^`/`~` in `package.json`, `=` in `Cargo.toml`) of the package being bumped, for a comment above it, and for an earlier revert:

```bash
git log --oneline -5 --grep="<package-name>"
```

Packages that have to move together, although Dependabot opens separate PRs for them:

- **`tonic`, `tonic-prost`, `tonic-prost-build`, `prost`, `prost-reflect`, `protox`** — code generated by `tonic-prost-build` needs the same `tonic` and `tonic-prost` minor version, and `build.rs` passes `protox`'s descriptors to `tonic-prost-build`, so both need the same `prost`. A PR for one of them alone fails to compile.
- **`@fortawesome/free-solid-svg-icons`, `@fortawesome/free-regular-svg-icons`** — on different majors their icon types are incompatible and `vue-tsc` fails. They also stay on the version the web app uses, which is in the header of `app/frontend/fontawesome/css/fontawesome.css` in `fleetyards/fleetyards`. `dependabot.yml` ignores their majors.
- **`gtk`, `gdkx11`** — pinned to the versions Tauri uses, as the comment in `Cargo.toml` says. Hold any bump until Tauri itself moves.

These need one hand-made PR that raises the whole set. Recommend that rather than retrying the single PRs.

**Known incompatibility — `typescript` 7.** It no longer exports the compiler that `vue-tsc` loads (`ERR_PACKAGE_PATH_NOT_EXPORTED: './lib/tsc'`). `dependabot.yml` ignores typescript majors; remove that entry once `vue-tsc` supports it.

#### Gate E — mergeable state

- `CLEAN` → go on.
- `BEHIND` → not a blocker, the merge queue tests each entry on top of `main`.
- `DIRTY` (conflicting) → comment `@dependabot recreate` and re-check next run.
- `UNKNOWN` → GitHub is still computing it; re-poll.
- `BLOCKED` → the required check has not passed; see Gate B.

### 4. Merge the safe ones

With a merge queue and auto-merge disabled, `gh pr merge` can fail with `Auto merge is not allowed for this repository`. Enqueue the PR directly:

```bash
id=$(gh pr view <number> --repo fleetyards/fy-overlay --json id --jq .id)
gh api graphql -f id="$id" \
  -f query='mutation($id:ID!){enqueuePullRequest(input:{pullRequestId:$id}){mergeQueueEntry{position state}}}'
```

npm PRs all touch `pnpm-lock.yaml` and cargo PRs all touch `src-tauri/Cargo.lock`, so two of the same ecosystem can conflict. Enqueue one npm and one cargo PR at a time, and the next once Dependabot has rebased it and Gate B passes again. Actions PRs can go in alongside.

A Tauri pair from Gate C is one npm and one cargo PR: enqueue both directly after each other, and check that **both** landed. If only one did, say so prominently, because `main` can't be released until the other follows.

Confirm that a PR landed rather than assuming it:

```bash
gh api graphql -F number=<number> -f query='query($number:Int!){repository(owner:"fleetyards",name:"fy-overlay"){pullRequest(number:$number){state isInMergeQueue timelineItems(last:1,itemTypes:[REMOVED_FROM_MERGE_QUEUE_EVENT]){nodes{... on RemovedFromMergeQueueEvent{reason}}}}}}'
```

### 5. Report

Group by outcome:

```
Merged / enqueued (N)
  #12  patch  rust  cargo group — serde 1.0.1 → 1.0.2, tokio 1.5.0 → 1.5.1

Held — needs a decision (N)
  #13  minor  js    tauri group — @tauri-apps/api 2.1.0 → 2.2.0
       Green, but the tauri crate is on 2.1, so the next release build would fail.
       Unblocked by raising the crate to 2.2.

Waiting for a rebase or CI (N)
Red CI (N)
```

List the packages of grouped PRs. For each held or red PR, say *why* in one line and what would unblock it. Read the release notes in the PR body and grep for the call sites, so the reason is concrete rather than "it's a major".

Do not merge anything in the held list without the user saying so.

---

## Error Handling

- **`gh` not authenticated** → tell the user to run `gh auth login` and stop.
- **Enqueueing rejected** → report the error, leave the PR open, continue with the rest of the queue.
- **Most of the queue still running CI** → merge what is green, list the pending ones, suggest re-running later.
- **Only one of the two builds fails** → likely platform-specific code (`src-tauri/src/*/windows.rs`, `src-tauri/src/*/linux.rs`); read that job's log before deciding.
- **Failure looks like flake** → do not merge; offer `gh run rerun <run-id> --failed` and re-check.
