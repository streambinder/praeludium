# Spec Kit Project Root Moves Inside .github

## Status

Accepted on 2026-12-14 by the repository owner.

## Context and Problem Statement

The Spec Kit scaffolding lives in two places at the repository
root: `.specify/` holds the commands, scripts, templates, memory,
and integrations, and `specs/` holds the feature artifacts. The
CI directory `.github/` holds only workflows, linters, and
Dependabot. The owner wants all method artifacts inside
`.github`, so the repository root carries no method artifact
outside it.

Two rules bind the choice. Unciae AGENTS.md §25 states that the
artifacts of a feature live in `specs/NNN-<short-name>/` at the
repository root, and that GitHub Spec Kit is the reference
implementation of the section. The move diverges from §25: the
feature artifacts move to `.github/specs/NNN-<short-name>/`. The
constitution of this repository derives every rule from unciae,
and unciae prevails on conflict. The divergence needs a recorded
decision and an amendment of §25, or the owner records that the
divergence stands without an amendment.

The investigation for spec 014 ran from scratch in a temporary
copy of master 8ac0c8b, with the Spec Kit 1.2.2 CLI. It shows
that the move works without a fork, and it shows the sharpest
edge: a refresh run from the repository root recreates a blank
root `.specify/`. The evidence is the Clarifications section of
`specs/014-spec-kit-github-root/spec.md`, tests T1 to T26.

## Considered Options

1. Keep the current layout. `.specify/` and `specs/` stay at
   the repository root. The layout stays fully supported, and
   no session discipline changes.
2. Move the Spec Kit project root inside `.github`.
   `.specify/` becomes `.github/.specify/`, and `specs/`
   becomes `.github/specs/`. The scripts resolve `.github` as
   the project root through the script-location fallback, and
   the CLI resolves it from inside `.github` or through
   `SPECIFY_INIT_DIR=.github`. No managed file changes
   content: the managed paths are relative to the project
   root.
3. Move only `.specify/` and leave `specs/` at the repository
   root. The scripts hardcode the spec directory to
   `$REPO_ROOT/specs`, where `REPO_ROOT` is the project root,
   so they would create a new `.github/specs/` and number the
   next feature 001, while the thirteen existing feature
   directories stay at the root. The numbering splits.
4. Keep `.specify/` at the repository root as a symlink into
   `.github/`. `init-options.json` records `allow_symlinks:
false`, and the bootstrap hierarchy must stay non-symlinked
   below the trusted project root.
5. Patch the managed files so that `specs/` stays at the
   repository root while `.specify/` moves. Every CLI refresh
   overwrites the patched scripts and commands, so the patch
   has to be re-applied at every upgrade. The move becomes a
   fork of the framework.

## Decision Outcome

Chosen option: option 2.

The move uses the directory-scoped design of Spec Kit: the
project is the directory that contains `.specify/`, so the
project root can sit inside `.github`. The move runs with
`git mv` and no content change to managed files, in one commit.
The constitution is amended to version 1.2.0 and records the
project root, the agent bootstrap rule, the distinction between
the project root and the repository root, and the prohibition
of a refresh from the repository root. The CLI stays at 1.2.2,
pinned by ADR 0001; the v1.5.0 release is a separate decision.
The pilot stays on praeludium only.

Justification: option 1 misses the stated goal. Option 3
breaks the feature numbering by construction. Option 4 fights
the recorded symlink setting. Option 5 fights the framework at
every upgrade for no functional gain, the same reason ADR 0001
rejected a custom layout. Option 2 is the only option that
reaches the goal without a fork, and its cost is session
discipline, recorded in the constitution.

## Consequences

- Positive: the repository root loses two entries, `.specify`
  and `specs`, and every method artifact lives under
  `.github/`.
- Positive: the move needs no patch to managed files, so a CLI
  refresh from inside `.github` applies cleanly and preserves
  the ratified constitution.
- Negative: the layout diverges from unciae §25 until §25 is
  amended. The amendment is proposed before or with the merge,
  or the owner records that the divergence stands.
- Negative: every agent session must treat `.github` as the
  Spec Kit project root and the repository root as the code
  root. The scripts return `.github` as `REPO_ROOT`, and a
  session that runs code or Git commands there on the strength
  of that value works in the wrong directory.
- Negative: the CLI fails from the repository root without
  `SPECIFY_INIT_DIR=.github`, and a refresh from the
  repository root recreates a blank root `.specify/` next to
  the moved one. The constitution prohibits that refresh, but
  no tool enforces the prohibition.
- Negative: `SPECIFY_FEATURE_DIRECTORY` values that are
  relative to the repository root fail with a doubled
  `.github` path. Sessions must use project-root-relative or
  absolute values.
- Neutral: the lint exclusion regular expression already
  matches the moved paths, so the push workflow needs only a
  comment update.
  CI still has to prove it.
- Neutral: the stale `feature.json` pointer on master stays
  out of scope. Its relative value stays valid after the move.
