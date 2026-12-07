# Slint for the UI, under its Royalty-free licence

_ADR 0001, recorded 2026-12-07 (session 2026-12-07__standalone-mvp)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

The digiplot UI uses Slint (chosen over egui/eframe and iced), with Windows as the main target. The `digiplot` binary uses Slint's Royalty-free licence, which allows the workspace's MIT OR Apache-2.0 licence but requires a Slint attribution in the app (AboutSlint or equivalent). `digiplot-core` never depends on Slint, so LiterArthur can link it without the licence clause.
