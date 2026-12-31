# gh-ops Phase 1 local rollout

# gh-ops Phase 1 implementation specification (#4 and #5)

Status: local draft derived from the reviewed global contract in RogerNavelsaker/home PR #27 at `e7e96af220b406279a1c0c968d5a28e836cbb476` (global spec `suite-phase1`, plan `suite-phase1-rollout`). Coordinator epic: `main-96eb41`; gh-ops coordinator gate: `main-d3c9e7`. Local owning seed: `setup-agent-trackers-5d95e4`.

## Final Rhizome source pin

Use this exact global order: `main-4d787c` verifies the Rhizome PR head; `main-5c574d` records explicit authorization for that exact verified head; then `main-55b710` merges and records the final Rhizome `main` SHA. The SHA is not present at the pinned planning revision. Development and tests may use the reviewed candidate Rhizome API, but the actual merged SHA recorded by `main-55b710` is required for final pin and source acceptance. Carry that exact value into the stats slice (`setup-agent-trackers-9225bb`) before final consumer pin/verification; do not infer a SHA or treat a candidate as final.

## Shared #4 pr-ship foundation

Development/tests for the shared foundation may use the reviewed candidate Rhizome API; final pin and source acceptance require the actual merged `main-55b710` SHA after `main-4d787c` verification and `main-5c574d` authorization. The foundation validates the PR head pin, ancestry, and current policy HEAD; rejects malformed/missing pins and stale or non-ancestor policy state; and creates the isolated detached workspace used by both verification paths. Implement/verify `GH_OPS_WORKSPACE_ROOT` for workspace discovery and clone destination, requiring an absolute path and owner/mode checks matching `XDG_CACHE_HOME`. Use `tempfile` for per-invocation roots and temporary test fixtures. Integration tests must not assume `/workspace`, host user state, network, or ambient tool paths. See `setup-agent-trackers-0d5837`.

## Independent verification paths

Both path slices depend only on the shared foundation. They have no dependency on each other.

- **`--verify-cmd`** (`setup-agent-trackers-f6861f`): development/tests may use the reviewed candidate Rhizome API; final source acceptance uses the exact merged SHA from `main-55b710`. Test valid command success; nonzero exit propagation; malformed/missing/mismatched/moved PR head; stale or non-ancestor policy HEAD; missing local pin object with no fetch; scrubbed environment; and existing caller compatibility. Rejections must fail closed without a success envelope. Record stdout, stderr, exit, and exact PR/source/policy revisions.
- **Espalier receipt** (`setup-agent-trackers-3762da`): development/tests may use the reviewed candidate Rhizome API; final source acceptance uses the exact merged SHA from `main-55b710`. Test with an inline local Espalier stub and `VerifyReport` fixture in a tempbin, so receipt handling is independently verifiable without the packaged Espalier installation. Accept only verifier exit 0 plus a fresh passing report with nonempty receipts, all schema 2, status `pass`, `working_tree_clean == Some(true)`, and `policy_commit` equal to the expected policy commit. Test malformed JSON, failure envelope/data null, nonzero exit, empty receipts, wrong schema/status/cleanliness/policy commit, stale policy HEAD, non-ancestor state, and source pin mismatch; all reject without success output or merge. Record the fixture, exact command, stdout/stderr/exit, and revisions.

## #5 stats

Implement stats through Rhizome `emit_with_stats`, retaining default output and post-subcommand/global flag compatibility. The stats slice is independent of #4. Development/tests may use the reviewed candidate API, but final source pin and acceptance use the exact Rhizome SHA from `main-55b710`, after `main-4d787c` verification and `main-5c574d` authorization. Test exact JSON/TOON UTF-8 bytes including Unicode and negative savings, stderr format, quiet stdout, CLI parser debug assertions, and stats flags after subcommands. Record exact commands/results and pin SHA in `setup-agent-trackers-9225bb`.

## Sandbox and external gates

Carry the global specification's Nix sandbox requirements into gh-ops source/package acceptance: `GH_OPS_WORKSPACE_ROOT` absolute and owner-checked, `tempfile` for temporary roots/fixtures, and `nixpkg-gh-ops/main/flake.nix` `nativeCheckInputs = [ pkgs.git pkgs.bash pkgs.coreutils ]` so checks receive required tools without host PATH assumptions.

Production verifier installation remains separate: global `main-f3c9e1` packages Espalier and `main-ce6e98` verifies matching installed versions and receipt compatibility on coordinator/workers. Explicit rollout sign-off `main-96f8ed` and joint gate activation `main-b68f68` remain separate authorization gates after local and package evidence. These external gates are not local Seeds edges. Local implementation completion does not activate production gates or authorize schema-2 receipt writes.

The local plan `suite-phase1-rollout` and local Seeds epic `setup-agent-trackers-5d95e4` own this repo’s sequencing and evidence. No Orca fixture dependency applies to gh-ops.
