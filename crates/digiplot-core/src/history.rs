//! Undo/redo over Project snapshots.

use serde::{Deserialize, Serialize};

use crate::project::Project;

/// The current Project with its undo and redo stacks of snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    current: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
}

impl History {
    pub fn new(project: Project) -> Self {
        Self {
            current: project,
            undo: Vec::new(),
            redo: Vec::new(),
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
        h.project()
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
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.edit(|p| p.add_dataset("B")).unwrap();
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
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.edit(|p| p.add_dataset("B")).unwrap();
        h.undo();
        assert!(h.can_redo());
        h.edit(|p| p.add_dataset("C")).unwrap();
        assert!(!h.can_redo());
        assert_eq!(names(&h), ["A", "C"]);
        assert!(!h.redo());
    }

    #[test]
    fn a_refused_edit_changes_nothing() {
        let mut h = History::new(Project::new("fig"));
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.undo();
        h.redo();
        h.undo();
        assert!(h.can_redo());
        let before = h.clone();
        // Half-applied edit that fails: the Project is restored, the redo stack kept.
        let r: Result<(), ProjectError> = h.edit(|p| {
            p.add_dataset("B")?;
            p.add_dataset("")?;
            Ok(())
        });
        assert_eq!(r, Err(ProjectError::BlankName));
        assert_eq!(h, before);
    }

    #[test]
    fn a_no_op_edit_adds_no_step() {
        let mut h = History::new(Project::new("fig"));
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.undo();
        h.edit(|_| Ok::<_, ProjectError>(())).unwrap();
        assert!(!h.can_undo());
        assert!(h.can_redo());
    }

    #[test]
    fn reset_forgets_history() {
        let mut h = History::new(Project::new("a"));
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.reset(Project::new("b"));
        assert_eq!(h.project().name, "b");
        assert!(!h.can_undo() && !h.can_redo());
    }

    #[test]
    fn history_serde_round_trip() {
        let mut h = History::new(Project::new("fig"));
        h.edit(|p| p.add_dataset("A")).unwrap();
        h.edit(|p| p.add_dataset("B")).unwrap();
        h.undo();
        let back: History = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
    }
}
