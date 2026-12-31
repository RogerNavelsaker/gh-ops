# gh-ops Phase 1 implementation specification (#4 and #5)

Status: local draft derived from the reviewed global contract in RogerNavelsaker/home PR #27 at `e7e96af220b406279a1c0c968d5a28e836cbb476` (global spec `suite-phase1`, plan `suite-phase1-rollout`). Coordinator epic: `main-96eb41`; gh-ops coordinator gate: `main-d3c9e7`. Local owning seed: `setup-agent-trackers-5d95e4`.

## #4 pr-ship gate

The gh-ops gate must validate the pinned pull request head and its ancestry against the current policy HEAD, reject stale policy HEADs and malformed or missing pins, and fail closed on mismatches. Preserve existing caller and CLI compatibility. The local acceptance evidence must record tested source revision, policy HEAD and PR head plus commands/results for valid pin, moved or wrong head, non-ancestor head, stale policy HEAD, malformed/missing pin, and existing caller compatibility paths. See local seed `setup-agent-trackers-0d5837`.

## #5 stats

Expose JSON/TOON output statistics while keeping default output behavior and CLI compatibility. Verify exact UTF-8 byte counts including Unicode and negative savings, stderr stats format, quiet stdout behavior, CLI parser debug assertions, and stats flags after subcommands. Record exact commands and results in local seed `setup-agent-trackers-9225bb`.

## External gates and rollout

The packaged Espalier receipt verifier is an external integration prerequisite: global `main-f3c9e1` packages it and `main-ce6e98` verifies installation/version/receipt compatibility on coordinator and workers. Entry requires the package to be available; exit requires matching installed version and compatibility evidence. This is not a local Seeds edge. Activation is separately gated by explicit rollout sign-off `main-96f8ed` and joint gate activation `main-b68f68`, after source and package evidence. Local implementation completion does not activate production gates or authorize schema-2 receipt writes.

The local plan `suite-phase1-rollout` and local Seeds epic `setup-agent-trackers-5d95e4` own this repo’s sequencing and evidence. No Orca fixture dependency applies to gh-ops.
