# Testing

This repo is qualified by a Rust contract model plus an Atto fixture, per
the mandatory language policy in README.md: Rust and Atto are the only
implementation and testing languages, negative cases are required, skipped
cases never count as passing, and runs record exact revisions and outcomes.

## Running the tests

The Rust crate for this repo (Cargo.toml, `tests/model.rs`, CI workflow)
is being introduced by PR #1 on branch `cluster/protocol-v1`. On that
branch:

```bash
cargo test --all-targets
```

This branch adds the Atto fixture and this testing document; it does not
duplicate the crate scaffolding, so the two branches compose without
conflict.

## Rust contract model — `tests/model.rs` (PR #1)

A std-only model of the protocol contract: no double ownership, credit
conservation, conditional liveness and traceability. Each rule carries a
positive and a negative case, and seeded tests replay from a deterministic
seed.

## Atto fixture — `atto/cluster_formal.atto`

The same rules expressed in Atto. Marked NOT_EXECUTED: the Atto backend
for this repo is not yet verified, so the fixture is a written contract,
not a passing test, until a backend runs it. Outcomes will be recorded
here with the exact revision.

## Qualification areas

README.md names: no double ownership, credit conservation, conditional
liveness and traceability. All four are covered by the model and mirrored
by the fixture.
