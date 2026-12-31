# gh-ops Phase 1 implementation specification (#4 and #5)

Status: local draft derived from the reviewed global contract in RogerNavelsaker/home PR #27 at `e7e96af220b406279a1c0c968d5a28e836cbb476` (global spec `suite-phase1`, plan `suite-phase1-rollout`). Coordinator epic: `main-96eb41`; gh-ops coordinator gate: `main-d3c9e7`. Local owning seed: `setup-agent-trackers-5d95e4`.

## #4 pr-ship gate

The merged rhizome SHA recorded by global seed `main-55b710` is a final source pin prerequisite; verify the gh-ops pin against that exact SHA before gate checks. The gh-ops gate validates the pinned pull request head and ancestry against current policy HEAD, rejects stale policy HEADs and malformed or missing pins, and fails closed on mismatches. Preserve existing caller and CLI compatibility.

Keep these acceptance paths separate and record exact commands, source revision, policy HEAD, PR head, stdout/stderr and exit behavior for each:

- **verify-cmd:** valid pinned head; wrong or moved head; non-ancestor head; stale policy HEAD; malformed/missing pin; existing caller invocation compatibility. Rejections must fail closed without reporting success.
- **Espalier receipt:** valid receipt with expected source/policy/PR pin; malformed, missing, mismatched and stale receipt/pin cases. Rejections must fail closed without reporting success or enabling integration.

See local seed `setup-agent-trackers-0d5837`.

## #5 stats

Expose JSON/TOON output statistics while keeping default output behavior and CLI compatibility. Verify exact UTF-8 byte counts including Unicode and negative savings, stderr stats format, quiet stdout behavior, CLI parser debug assertions, and stats flags after subcommands. Record exact commands and results in local seed `setup-agent-trackers-9225bb`. #5 is independent of #4; no local blocker edge connects them.

## External gates and rollout

The packaged Espalier receipt verifier is an external integration prerequisite: global `main-f3c9e1` packages it and `main-ce6e98` verifies installation/version/receipt compatibility on coordinator and workers. Entry requires the package to be available; exit requires matching installed version and compatibility evidence. This is not a local Seeds edge. Activation is separately gated by explicit rollout sign-off `main-96f8ed` and joint gate activation `main-b68f68`, after source and package evidence. Local implementation completion does not activate production gates or authorize schema-2 receipt writes.

The local plan `suite-phase1-rollout` and local Seeds epic `setup-agent-trackers-5d95e4` own this repo’s sequencing and evidence. No Orca fixture dependency applies to gh-ops.
