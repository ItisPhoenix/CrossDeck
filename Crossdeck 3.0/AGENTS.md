# CrossDeck 3.0 agent rules

Scope: this directory is v3; parent repository also contains v2. Do not alter v2.
Read STATUS.md, DECISIONS.md and the master build prompt before continuing.
Work one milestone at a time. Current authorization includes M2; do not start M3.
Use Rust core, Tauri 2/Svelte 5 Windows shell, Kotlin/Compose Android shell.
Keep brand metadata in brand.json and shared design values in design/tokens.json.
Verify actual package versions, signatures and licenses from official sources before use.
No invented results: distinguish automated checks, local smoke checks, and real-device acceptance.
No custom crypto, no automatic imported commands, no secrets or local SDK paths in Git.
Use crossdeck-3.0 for every commit; no force push or history rewriting.
Before milestone commit: format, lint and tests green; STATUS updated; acceptance evidence recorded.
Tag v3.0.0-m<N> only after M<N> acceptance. Push branch and tag when origin exists.
Bootstrap missing tools from official channels; document privilege or external-device blockers.
Record non-trivial choices and pivots in DECISIONS.md. Preserve error handling and accessibility.
Use small solutions. Do not advertise placeholder crates as implemented features.
Use Luna (gpt-6-luna) for future subagents. Keep intermediate commits local; one combined branch-and-tag push per milestone.
