//! Undo/redo over Project snapshots.

use serde::{Deserialize, Serialize};

use crate::project::{Figure, Project, ProjectError};

/// The current Project with its undo and redo stacks of snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    current: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// Key of the run of merging edits in progress, if any (see [`History::edit_merged`]).
    #[serde(skip)]
    run: Option<String>,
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
    /// and the redo stack is cleared. On `Err`, or if nothing changed, the Project and both
    /// stacks are left exactly as they were.
    pub fn edit<R, E>(&mut self, f: impl FnOnce(&mut Project) -> Result<R, E>) -> Result<R, E> {
        self.run = None;
        self.apply(f)
    }

    /// [`History::edit`] on the Figure at `figure`; `Err` (with the History untouched) if there is
    /// no such Figure.
    pub fn edit_figure<R, E: From<ProjectError>>(
        &mut self,
        figure: usize,
        f: impl FnOnce(&mut Figure) -> Result<R, E>,
    ) -> Result<R, E> {
        self.edit(|p| f(p.figure_mut(figure)?))
    }

    /// Like [`History::edit`], but consecutive merging edits with the same `key` share one undo
    /// step (a run of arrow-key nudges). The run ends at any other edit, an undo or redo, a
    /// different key or [`History::end_run`]. A refused or no-op edit leaves the run as it was.
    pub fn edit_merged<R, E>(
        &mut self,
        key: &str,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<R, E> {
        let continuing = self.run.as_deref() == Some(key) && !self.undo.is_empty();
        let before_len = self.undo.len();
        let before = self.current.clone();
        let result = self.apply(f);
        if result.is_ok() && self.current != before {
            if continuing {
                // Keep the step that opened the run; drop the one `apply` just pushed.
                self.undo.truncate(before_len);
            }
            self.run = Some(key.to_string());
        }
        result
    }

    /// [`History::edit_merged`] on the Figure at `figure`; `Err` (with the History untouched) if
    /// there is no such Figure.
    pub fn edit_figure_merged<R, E: From<ProjectError>>(
        &mut self,
        figure: usize,
        key: &str,
        f: impl FnOnce(&mut Figure) -> Result<R, E>,
    ) -> Result<R, E> {
        self.edit_merged(key, |p| f(p.figure_mut(figure)?))
    }

    /// End the run of merging edits: the next one starts a new undo step.
    pub fn end_run(&mut self) {
        self.run = None;
    }

    fn apply<R, E>(&mut self, f: impl FnOnce(&mut Project) -> Result<R, E>) -> Result<R, E> {
        let before = self.current.clone();
        match f(&mut self.current) {
            Ok(r) => {
                if self.current != before {
                    self.undo.push(before);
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

    /// Step back; false if there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        self.run = None;
        match self.undo.pop() {
            Some(previous) => {
                self.redo
                    .push(std::mem::replace(&mut self.current, previous));
                true
            }
            None => false,
        }
    }

    /// Step forward again; false if there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        self.run = None;
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.current, next));
                true
            }
            None => false,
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
}
