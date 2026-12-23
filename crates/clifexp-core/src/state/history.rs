use clifexp_platform::vfs::VPath;

use super::req::ReqId;

/// Maximum number of directories kept on each side of the navigation history.
pub const NAV_HISTORY_LIMIT: usize = 100;

/// Direction of a pending history navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavMove {
    /// Moving to the previously visited directory.
    Back,
    /// Moving to the directory left by the last `Back`.
    Forward,
}

/// Back/forward directory history of the Explorer, updated only when a directory load succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavHistory {
    back: Vec<VPath>,
    forward: Vec<VPath>,
    pending: Option<(ReqId, NavMove)>,
}

impl NavHistory {
    /// Creates an empty history.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
            pending: None,
        }
    }

    /// Returns `true` when there is a directory to go back to.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Returns `true` when there is a directory to go forward to.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Returns the directory a move in `direction` would load, without changing the history.
    #[must_use]
    pub fn peek(&self, direction: NavMove) -> Option<&VPath> {
        match direction {
            NavMove::Back => self.back.last(),
            NavMove::Forward => self.forward.last(),
        }
    }

    /// Records that the directory load `req` is a history move in `direction`.
    pub fn begin_move(&mut self, req: ReqId, direction: NavMove) {
        self.pending = Some((req, direction));
    }

    /// Updates the stacks after the load `req` moved the Explorer from `left` to another directory.
    pub fn commit(&mut self, req: ReqId, left: VPath) {
        match self.pending.take().filter(|(pending, _)| *pending == req) {
            Some((_, NavMove::Back)) => {
                let _ = self.back.pop();
                push_capped(&mut self.forward, left);
            }
            Some((_, NavMove::Forward)) => {
                let _ = self.forward.pop();
                push_capped(&mut self.back, left);
            }
            None => {
                push_capped(&mut self.back, left);
                self.forward.clear();
            }
        }
    }

    /// Forgets a pending history move after its load failed or reloaded the same directory.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
}

fn push_capped(stack: &mut Vec<VPath>, path: VPath) {
    if stack.last() == Some(&path) {
        return;
    }
    if stack.len() == NAV_HISTORY_LIMIT {
        let _ = stack.remove(0);
    }
    stack.push(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::req::ReqSlot;

    fn p(path: &str) -> VPath {
        VPath::local(path)
    }

    #[test]
    fn plain_navigation_pushes_back_and_clears_forward() {
        let mut slot = ReqSlot::new();
        let mut history = NavHistory::new();
        history.commit(slot.next(), p("/a"));
        history.commit(slot.next(), p("/b"));
        assert_eq!(history.peek(NavMove::Back), Some(&p("/b")));
        assert!(!history.can_go_forward());

        let req = slot.next();
        history.begin_move(req, NavMove::Back);
        history.commit(req, p("/c"));
        assert_eq!(history.peek(NavMove::Back), Some(&p("/a")));
        assert_eq!(history.peek(NavMove::Forward), Some(&p("/c")));

        history.commit(slot.next(), p("/b"));
        assert!(!history.can_go_forward());
        assert_eq!(history.peek(NavMove::Back), Some(&p("/b")));
    }

    #[test]
    fn forward_move_pops_forward_and_pushes_back() {
        let mut slot = ReqSlot::new();
        let mut history = NavHistory::new();
        history.commit(slot.next(), p("/a"));
        let back = slot.next();
        history.begin_move(back, NavMove::Back);
        history.commit(back, p("/b"));
        assert!(!history.can_go_back());

        let fwd = slot.next();
        history.begin_move(fwd, NavMove::Forward);
        history.commit(fwd, p("/a"));
        assert_eq!(history.peek(NavMove::Back), Some(&p("/a")));
        assert!(!history.can_go_forward());
    }

    #[test]
    fn pending_move_for_another_request_counts_as_plain_navigation() {
        let mut slot = ReqSlot::new();
        let mut history = NavHistory::new();
        history.commit(slot.next(), p("/a"));
        history.commit(slot.next(), p("/b"));
        let stale = slot.next();
        history.begin_move(stale, NavMove::Back);
        history.commit(slot.next(), p("/c"));
        assert_eq!(history.peek(NavMove::Back), Some(&p("/c")));
        assert!(!history.can_go_forward());

        history.begin_move(slot.next(), NavMove::Back);
        history.cancel_pending();
        history.commit(slot.next(), p("/d"));
        assert_eq!(history.peek(NavMove::Back), Some(&p("/d")));
    }

    #[test]
    fn stacks_are_capped_and_skip_consecutive_duplicates() {
        let mut slot = ReqSlot::new();
        let mut history = NavHistory::new();
        for i in 0..(NAV_HISTORY_LIMIT + 5) {
            history.commit(slot.next(), p(&format!("/d{i}")));
        }
        history.commit(slot.next(), p(&format!("/d{}", NAV_HISTORY_LIMIT + 4)));
        assert_eq!(history.back.len(), NAV_HISTORY_LIMIT);
        assert_eq!(history.back.first(), Some(&p("/d5")));
    }
}
