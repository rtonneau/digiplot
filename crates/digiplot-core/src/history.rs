//! Undo/redo over Project snapshots.

use serde::{Deserialize, Serialize};

use crate::project::{Figure, Project, ProjectError};

/// One undo or redo step: the Project as it was on the other side of the step, and the Figure the
/// step changed (`None` for a Project-level step that touched no Figure, such as a change of the
/// Shared metadata).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    project: Project,
    figure: Option<usize>,
}

/// What an undo or redo did, for the UI: the Figure it changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepReport {
    /// The index of the Figure the step changed, to show it: `None` for a Project-level step that
    /// touched no Figure. It is the index the Figure had when the step was made (for an added
    /// Figure, the one added; for a removed one, the one removed), kept inside the Figures the
    /// Project has now, so undoing an add shows the Figure that took its place, or the last one.
    pub figure: Option<usize>,
}

/// The current Project with its undo and redo stacks of snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    current: Project,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Key and Figure of the run of merging edits in progress, if any (see
    /// [`History::edit_merged`]).
    #[serde(skip)]
    run: Option<(String, Option<usize>)>,
}

impl History {
    pub fn new(project: Project) -> Self {
        Self {
            current: project,
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
        }
    }

    /// The current Project.
    pub fn project(&self) -> &Project {
        &self.current
    }

    /// Replace the whole Project (a new or opened Project) and forget the history.
    pub fn reset(&mut self, project: Project) {
        *self = Self::new(project);
    }

    /// Apply an edit. On `Ok` that changed the Project, the previous state becomes an undo step
    /// that changed no Figure in particular, and the redo stack is cleared. On `Err`, or if
    /// nothing changed, the Project and both stacks are left exactly as they were.
    pub fn edit<R, E>(&mut self, f: impl FnOnce(&mut Project) -> Result<R, E>) -> Result<R, E> {
        self.edit_at(None, f)
    }

    /// [`History::edit`] that records the Figure the step changes (`None` for a Project-level
    /// step), which undo and redo then report. A Project-level operation that adds, renames or
    /// removes a Figure names that Figure.
    pub fn edit_at<R, E>(
        &mut self,
        figure: Option<usize>,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<R, E> {
        self.run = None;
        self.apply(figure, f)
    }

    /// [`History::edit`] on the Figure at `figure`, recorded as the step's Figure; `Err` (with
    /// the History untouched) if there is no such Figure.
    pub fn edit_figure<R, E: From<ProjectError>>(
        &mut self,
        figure: usize,
        f: impl FnOnce(&mut Figure) -> Result<R, E>,
    ) -> Result<R, E> {
        self.edit_at(Some(figure), |p| f(p.figure_mut(figure)?))
    }

    /// Like [`History::edit`], but consecutive merging edits with the same `key` share one undo
    /// step (a run of arrow-key nudges). The run ends at any other edit, an undo or redo, a
    /// different key or [`History::end_run`]. A refused or no-op edit leaves the run as it was.
    pub fn edit_merged<R, E>(
        &mut self,
        key: &str,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<R, E> {
        self.merged(None, key, f)
    }

    /// [`History::edit_merged`] on the Figure at `figure`, recorded as the step's Figure; `Err`
    /// (with the History untouched) if there is no such Figure. Edits of different Figures never
    /// share a step, whatever their key.
    pub fn edit_figure_merged<R, E: From<ProjectError>>(
        &mut self,
        figure: usize,
        key: &str,
        f: impl FnOnce(&mut Figure) -> Result<R, E>,
    ) -> Result<R, E> {
        self.merged(Some(figure), key, |p| f(p.figure_mut(figure)?))
    }

    fn merged<R, E>(
        &mut self,
        figure: Option<usize>,
        key: &str,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<R, E> {
        let continuing = self
            .run
            .as_ref()
            .is_some_and(|(k, fig)| k == key && *fig == figure)
            && !self.undo.is_empty();
        let before_len = self.undo.len();
        let before = self.current.clone();
        let result = self.apply(figure, f);
        if result.is_ok() && self.current != before {
            if continuing {
                // Keep the step that opened the run; drop the one `apply` just pushed.
                self.undo.truncate(before_len);
            }
            self.run = Some((key.to_string(), figure));
        }
        result
    }

    /// End the run of merging edits: the next one starts a new undo step.
    pub fn end_run(&mut self) {
        self.run = None;
    }

    fn apply<R, E>(
        &mut self,
        figure: Option<usize>,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<R, E> {
        let before = self.current.clone();
        match f(&mut self.current) {
            Ok(r) => {
                if self.current != before {
                    self.undo.push(Step {
                        project: before,
                        figure,
                    });
                    self.redo.clear();
                }
                Ok(r)
            }
            Err(e) => {
                self.current = before;
                Err(e)
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Step back, reporting the Figure the step changed; `None` if there is nothing to undo.
    pub fn undo_step(&mut self) -> Option<StepReport> {
        self.run = None;
        let step = self.undo.pop()?;
        let undone = std::mem::replace(&mut self.current, step.project);
        self.redo.push(Step {
            project: undone,
            figure: step.figure,
        });
        Some(self.report(step.figure))
    }

    /// Step forward again, reporting the Figure the step changed; `None` if there is nothing to
    /// redo.
    pub fn redo_step(&mut self) -> Option<StepReport> {
        self.run = None;
        let step = self.redo.pop()?;
        let redone = std::mem::replace(&mut self.current, step.project);
        self.undo.push(Step {
            project: redone,
            figure: step.figure,
        });
        Some(self.report(step.figure))
    }

    /// Step back; false if there is nothing to undo (see [`History::undo_step`]).
    pub fn undo(&mut self) -> bool {
        self.undo_step().is_some()
    }

    /// Step forward again; false if there is nothing to redo (see [`History::redo_step`]).
    pub fn redo(&mut self) -> bool {
        self.redo_step().is_some()
    }

    /// Forget the steps that lead to a Project for which `keep` is false, and every step beyond
    /// it (an undo that went through that Project could not go on). A Save calls this once it has
    /// deleted the folders of removed Figures, with a test that every Figure's image is still on
    /// disk, so no undo or redo brings back a Figure whose image is gone.
    pub fn prune(&mut self, keep: impl Fn(&Project) -> bool) {
        self.run = None;
        for stack in [&mut self.undo, &mut self.redo] {
            // The last entry is the nearest state; cut at the nearest one that is not kept.
            if let Some(cut) = stack.iter().rposition(|step| !keep(&step.project)) {
                stack.drain(..=cut);
            }
        }
    }

    fn report(&self, figure: Option<usize>) -> StepReport {
        let last = self.current.figures.len().saturating_sub(1);
        StepReport {
            figure: figure.map(|i| i.min(last)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectError;

    fn names(h: &History) -> Vec<String> {
        h.project().figures[0]
            .datasets
            .iter()
            .map(|d| d.name.clone())
            .collect()
    }

    #[test]
    fn undo_and_redo_walk_the_snapshots() {
        let mut h = History::new(Project::new("fig"));
        assert!(!h.can_undo() && !h.can_redo());
        assert!(!h.undo() && !h.redo());
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.edit_figure(0, |f| f.add_dataset("B")).unwrap();
        assert_eq!(names(&h), ["A", "B"]);
        assert!(h.undo());
        assert_eq!(names(&h), ["A"]);
        assert!(h.can_redo());
        assert!(h.undo());
        assert!(names(&h).is_empty());
        assert!(!h.undo());
        assert!(h.redo());
        assert!(h.redo());
        assert_eq!(names(&h), ["A", "B"]);
        assert!(!h.redo());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.edit_figure(0, |f| f.add_dataset("B")).unwrap();
        h.undo();
        assert!(h.can_redo());
        h.edit_figure(0, |f| f.add_dataset("C")).unwrap();
        assert!(!h.can_redo());
        assert_eq!(names(&h), ["A", "C"]);
        assert!(!h.redo());
    }

    #[test]
    fn a_refused_edit_changes_nothing() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.undo();
        h.redo();
        h.undo();
        assert!(h.can_redo());
        let before = h.clone();
        // Half-applied edit that fails: the Project is restored, the redo stack kept.
        let r: Result<(), ProjectError> = h.edit_figure(0, |f| {
            f.add_dataset("B")?;
            f.add_dataset("")?;
            Ok(())
        });
        assert_eq!(r, Err(ProjectError::BlankName));
        assert_eq!(h, before);
    }

    #[test]
    fn a_no_op_edit_adds_no_step() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.undo();
        h.edit(|_| Ok::<_, ProjectError>(())).unwrap();
        assert!(!h.can_undo());
        assert!(h.can_redo());
    }

    #[test]
    fn merged_edits_with_the_same_key_are_one_step() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("B"))
            .unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("C"))
            .unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("D"))
            .unwrap();
        assert_eq!(names(&h), ["A", "B", "C", "D"]);
        assert!(h.undo());
        assert_eq!(names(&h), ["A"]);
        assert!(h.undo());
        assert!(!h.undo());
        assert!(h.redo() && h.redo());
        assert_eq!(names(&h), ["A", "B", "C", "D"]);
    }

    #[test]
    fn a_different_key_or_other_edit_ends_the_run() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure_merged(0, "a", |f| f.add_dataset("A"))
            .unwrap();
        h.edit_figure_merged(0, "b", |f| f.add_dataset("B"))
            .unwrap();
        h.edit_figure_merged(0, "b", |f| f.add_dataset("C"))
            .unwrap();
        h.edit_figure(0, |f| f.add_dataset("D")).unwrap();
        h.edit_figure_merged(0, "b", |f| f.add_dataset("E"))
            .unwrap();
        // Steps: A | B+C | D | E.
        h.undo();
        assert_eq!(names(&h), ["A", "B", "C", "D"]);
        h.undo();
        assert_eq!(names(&h), ["A", "B", "C"]);
        h.undo();
        assert_eq!(names(&h), ["A"]);
        h.undo();
        assert!(names(&h).is_empty());
        assert!(!h.can_undo());
    }

    #[test]
    fn undo_redo_and_end_run_end_the_run() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure_merged(0, "k", |f| f.add_dataset("A"))
            .unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("B"))
            .unwrap();
        h.undo();
        h.redo();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("C"))
            .unwrap();
        h.undo();
        assert_eq!(names(&h), ["A", "B"]);
        h.edit_figure_merged(0, "k", |f| f.add_dataset("D"))
            .unwrap();
        h.end_run();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("E"))
            .unwrap();
        h.undo();
        assert_eq!(names(&h), ["A", "B", "D"]);
    }

    #[test]
    fn a_refused_or_no_op_merged_edit_keeps_the_run() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure_merged(0, "k", |f| f.add_dataset("A"))
            .unwrap();
        let r: Result<(), ProjectError> =
            h.edit_figure_merged(0, "k", |f| f.add_dataset("").map(|_| ()));
        assert_eq!(r, Err(ProjectError::BlankName));
        h.edit_merged("k", |_| Ok::<_, ProjectError>(())).unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("B"))
            .unwrap();
        h.undo();
        assert!(names(&h).is_empty());
    }

    #[test]
    fn a_merged_edit_clears_redo_when_it_starts_a_step() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.undo();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("B"))
            .unwrap();
        assert!(!h.can_redo());
    }

    #[test]
    fn reset_forgets_history() {
        let mut h = History::new(Project::new("a"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.reset(Project::new("b"));
        assert_eq!(h.project().name, "b");
        assert!(!h.can_undo() && !h.can_redo());
    }

    #[test]
    fn history_serde_round_trip() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.edit_figure(0, |f| f.add_dataset("B")).unwrap();
        h.undo();
        let back: History = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
    }

    fn two_figures() -> History {
        let mut p = Project::new("fig");
        p.figures.push(Figure::new("second"));
        History::new(p)
    }

    #[test]
    fn an_edit_of_one_figure_leaves_the_other_and_is_one_undo_step() {
        let mut h = two_figures();
        h.edit_figure(1, |f| f.add_dataset("B")).unwrap();
        h.edit_figure_merged(1, "k", |f| f.add_dataset("C"))
            .unwrap();
        h.edit_figure_merged(1, "k", |f| f.add_dataset("D"))
            .unwrap();
        let datasets = |h: &History, i: usize| -> Vec<String> {
            h.project().figures[i]
                .datasets
                .iter()
                .map(|d| d.name.clone())
                .collect()
        };
        assert_eq!(datasets(&h, 1), ["B", "C", "D"]);
        assert!(datasets(&h, 0).is_empty());
        // The merged run is one step, the first edit another.
        assert!(h.undo());
        assert_eq!(datasets(&h, 1), ["B"]);
        assert!(h.undo() && !h.undo());
        assert!(datasets(&h, 1).is_empty() && datasets(&h, 0).is_empty());
        assert!(h.redo() && h.redo());
        assert_eq!(datasets(&h, 1), ["B", "C", "D"]);
    }

    #[test]
    fn editing_a_figure_that_is_not_there_is_refused_and_changes_nothing() {
        let mut h = two_figures();
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        h.undo();
        let before = h.clone();
        assert_eq!(
            h.edit_figure(2, |f| f.add_dataset("X")),
            Err(ProjectError::NoSuchFigure(2))
        );
        assert_eq!(
            h.edit_figure_merged(5, "k", |f| f.add_dataset("X")),
            Err(ProjectError::NoSuchFigure(5))
        );
        assert_eq!(h, before);
        assert!(h.can_redo(), "the redo stack is kept");
    }

    #[test]
    fn undo_and_redo_report_the_figure_each_step_changed() {
        let mut h = two_figures();
        h.edit_figure(1, |f| f.add_dataset("B")).unwrap();
        h.edit_figure(0, |f| f.add_dataset("A")).unwrap();
        // A Project-level step touches no Figure.
        h.edit(|p| {
            p.name = "renamed".into();
            Ok::<_, ProjectError>(())
        })
        .unwrap();
        h.edit_at(Some(1), |p| p.rename_figure(1, "Second"))
            .unwrap();

        let fig = |r: Option<StepReport>| r.map(|r| r.figure);
        assert_eq!(fig(h.undo_step()), Some(Some(1)));
        assert_eq!(fig(h.undo_step()), Some(None));
        assert_eq!(fig(h.undo_step()), Some(Some(0)));
        assert_eq!(fig(h.undo_step()), Some(Some(1)));
        assert_eq!(fig(h.undo_step()), None);
        assert_eq!(fig(h.redo_step()), Some(Some(1)));
        assert_eq!(fig(h.redo_step()), Some(Some(0)));
        assert_eq!(fig(h.redo_step()), Some(None));
        assert_eq!(fig(h.redo_step()), Some(Some(1)));
        assert_eq!(fig(h.redo_step()), None);
        assert_eq!(h.project().name, "renamed");
        assert_eq!(
            h.project().figures[1].metadata.figure.as_deref(),
            Some("Second")
        );
    }

    #[test]
    fn merged_steps_report_their_figure_and_never_span_two_figures() {
        let mut h = two_figures();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("A"))
            .unwrap();
        h.edit_figure_merged(0, "k", |f| f.add_dataset("B"))
            .unwrap();
        // Same key, other Figure: a new step.
        h.edit_figure_merged(1, "k", |f| f.add_dataset("C"))
            .unwrap();
        h.edit_figure_merged(1, "k", |f| f.add_dataset("D"))
            .unwrap();
        assert_eq!(h.undo_step(), Some(StepReport { figure: Some(1) }));
        assert_eq!(h.undo_step(), Some(StepReport { figure: Some(0) }));
        assert_eq!(h.undo_step(), None);
        assert!(h.project().figures.iter().all(|f| f.datasets.is_empty()));
    }

    #[test]
    fn undoing_an_add_or_redoing_a_remove_reports_a_figure_that_is_still_there() {
        let mut h = History::new(Project::new("fig"));
        h.edit_at(Some(1), |p| p.add_figure(Figure::new("b")))
            .unwrap();
        h.edit_at(Some(2), |p| p.add_figure(Figure::new("c")))
            .unwrap();
        // The added Figure is gone after the undo: the report names one that exists.
        assert_eq!(h.undo_step(), Some(StepReport { figure: Some(1) }));
        assert_eq!(h.undo_step(), Some(StepReport { figure: Some(0) }));
        assert_eq!(h.project().figures.len(), 1);
        assert_eq!(h.redo_step(), Some(StepReport { figure: Some(1) }));
        assert_eq!(h.project().figures.len(), 2);
    }

    #[test]
    fn a_refused_or_no_op_step_records_no_figure() {
        let mut h = two_figures();
        assert_eq!(
            h.edit_at(Some(1), |p| p.remove_figure(5).map(|_| ())),
            Err(ProjectError::NoSuchFigure(5))
        );
        h.edit_at(Some(1), |_| Ok::<_, ProjectError>(())).unwrap();
        assert!(!h.can_undo());
    }

    #[test]
    fn prune_forgets_the_steps_that_lead_to_a_rejected_project() {
        let mut h = History::new(Project::new("a"));
        // States: [a] <- [a b] <- [a b c] <- [a b c d] (current), then undo twice for redo.
        for slug in ["b", "c", "d"] {
            h.edit_at(None, |p| p.add_figure(Figure::new(slug)))
                .unwrap();
        }
        let has = |p: &Project, slug: &str| p.figures.iter().any(|f| f.slug == slug);
        // Rejecting every Project that lacks `b`: only the first state does.
        h.prune(|p| has(p, "b"));
        assert!(h.undo_step().is_some() && h.undo_step().is_some());
        assert!(!h.can_undo(), "the state without `b` is gone");
        assert!(h.can_redo());

        // The nearest rejected state cuts everything beyond it, even kept ones.
        let mut h = History::new(Project::new("a"));
        for slug in ["b", "c", "d"] {
            h.edit_at(None, |p| p.add_figure(Figure::new(slug)))
                .unwrap();
        }
        h.undo();
        h.undo();
        h.undo();
        // Redo holds [a b c d], [a b c], [a b] (nearest last); reject `c`.
        h.prune(|p| !has(p, "c"));
        assert!(h.redo());
        assert_eq!(h.project().figures.len(), 2);
        assert!(!h.redo(), "the step to `c` and the one after it are gone");
    }
}
