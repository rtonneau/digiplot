# A Dataset's Marker list, when present, is what Snap's Markers option snaps onto

_ADR 0013, recorded 2026-12-10 (session 2026-12-10__marker-list-clear-dataset)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Live marker detection around the cursor misses some symbols (a thin anti-aliased ring at a strict tolerance) and finds some that are not data (the legend sample). We chose to let the user review the detection as a Marker list saved with the Dataset: it holds the detected markers, the boxed markers and the removed positions. When a Dataset has a Marker list, Snap's Markers option snaps onto that list only, so a removed marker is never a target and a boxed one always is. Without a list, Snap keeps detecting live. As a result, a list goes stale when the Dataset colour or tolerance changes, until the user presses Detect again; we accepted that so a reviewed list stays predictable.
