# Implementation Plan

**Session:** auto-trace pink curve follows yellow
**Date:** 2026-12-08T22:36:23.510Z
**Estimated effort:** 3 hours

## Strategy

First the core: covering colours in the trace Grid, a weighted best-path score, the report of hidden stretches, and the `follow_hidden` flag on `Operation::AutoTrace`, all with a synthetic regression test. Then the plumbing: the app setting and checkboxes, the MCP argument, and the docs.

## Tickets Overview

- **Ticket 1:** Core: a Line trace follows hidden stretches along other Datasets' curves (`trace.rs`, `ops.rs`), with regression tests.
- **Ticket 2:** Plumbing: the "Follow other curves where hidden" setting and checkboxes (GUI, settings.json), the MCP `follow_hidden` argument, and the docs.

## Sequencing Rationale

Ticket 2 only passes the flag that ticket 1 adds. Each ticket leaves fmt, clippy and the tests passing.

## Risks & Mitigation

- **Risk:** the weighted score changes today's traces → **Mitigation:** with no covering colours, every run is a target run and the score is today's columns count, so `follow_hidden = false` output is identical. Existing tests run unchanged.
- **Risk:** a path drifts onto a covering curve where the target continues elsewhere → **Mitigation:** target columns score strictly more, so the target path always wins over a covering detour. A regression test checks that the Points lie on pink where the curves separate.
- **Risk:** a covering curve alone (no target) becomes the curve → **Mitigation:** a path with no target run is rejected. Test: a figure with no target pixels still reports nothing matched.

## Assumptions

- Each covering curve has its own Dataset, with a usable colour and tolerance (`trace_settings()`).
