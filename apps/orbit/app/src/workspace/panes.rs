//! Split-pane tree for a tab.

use crate::terminal::TerminalView;
use gpui::{Bounds, Entity, EntityId, Pixels};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Children side by side (vertical divider).
    Horizontal,
    /// Children stacked (horizontal divider).
    Vertical,
}

pub enum PaneNode {
    Leaf(Entity<TerminalView>),
    Split {
        axis: Axis,
        children: Vec<PaneNode>,
        /// Fractions summing to 1.0.
        ratios: Vec<f32>,
        /// Last laid-out bounds, for divider dragging.
        bounds: Rc<Cell<Bounds<Pixels>>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl PaneNode {
    pub fn find(&self, id: EntityId) -> Option<&Entity<TerminalView>> {
        match self {
            Self::Leaf(pane) => (pane.entity_id() == id).then_some(pane),
            Self::Split { children, .. } => children.iter().find_map(|c| c.find(id)),
        }
    }

    pub fn first(&self) -> Option<&Entity<TerminalView>> {
        match self {
            Self::Leaf(pane) => Some(pane),
            Self::Split { children, .. } => children.first()?.first(),
        }
    }

    pub fn leaves(&self) -> Vec<Entity<TerminalView>> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut Vec<Entity<TerminalView>>) {
        match self {
            PaneNode::Leaf(v) => out.push(v.clone()),
            PaneNode::Split { children, .. } => children.iter().for_each(|c| c.collect(out)),
        }
    }

    /// The most panes side by side anywhere.
    pub fn columns(&self) -> usize {
        match self {
            PaneNode::Leaf(_) => 1,
            PaneNode::Split { axis, children, .. } => {
                let each = children.iter().map(|c| c.columns());
                match axis {
                    Axis::Horizontal => each.sum(),
                    Axis::Vertical => each.max().unwrap_or(1),
                }
            }
        }
    }

    pub fn contains(&self, id: EntityId) -> bool {
        match self {
            PaneNode::Leaf(v) => v.entity_id() == id,
            PaneNode::Split { children, .. } => children.iter().any(|c| c.contains(id)),
        }
    }

    /// `target`'s share of this node's width and height (0..1 each), from
    /// the split ratios alone, so it's right even before anything is drawn.
    pub fn share(&self, target: EntityId) -> Option<(f32, f32)> {
        match self {
            PaneNode::Leaf(v) => (v.entity_id() == target).then_some((1.0, 1.0)),
            PaneNode::Split {
                axis,
                children,
                ratios,
                ..
            } => children.iter().zip(ratios).find_map(|(c, r)| {
                let (w, h) = c.share(target)?;
                Some(match axis {
                    Axis::Horizontal => (w * r, h),
                    Axis::Vertical => (w, h * r),
                })
            }),
        }
    }

    /// Move the divider beside `target` along `axis` by `step` (a fraction
    /// of the split): the one on the side `dir` points to (+1 right/down,
    /// -1 left/up), or the other one at the edge. The innermost split along
    /// that axis moves. False when there's no such divider.
    pub fn nudge(&mut self, target: EntityId, axis: Axis, dir: f32, step: f32) -> bool {
        let PaneNode::Split {
            axis: a,
            children,
            ratios,
            ..
        } = self
        else {
            return false;
        };
        let Some(i) = children.iter().position(|c| c.contains(target)) else {
            return false;
        };
        if children[i].nudge(target, axis, dir, step) {
            return true;
        }
        let n = children.len();
        if *a != axis || n < 2 {
            return false;
        }
        let d = if dir > 0.0 {
            if i + 1 < n {
                i
            } else {
                i - 1
            }
        } else if i > 0 {
            i - 1
        } else {
            i
        };
        let pair = ratios[d] + ratios[d + 1];
        let new = clamp_split(ratios[d] + dir * step, pair);
        ratios[d] = new;
        ratios[d + 1] = pair - new;
        true
    }

    /// Split the leaf `target` along `axis`, inserting `new` after it.
    pub fn split(&mut self, target: EntityId, axis: Axis, new: Entity<TerminalView>) -> bool {
        match self {
            PaneNode::Leaf(v) if v.entity_id() == target => {
                let old = PaneNode::Leaf(v.clone());
                *self = PaneNode::Split {
                    axis,
                    children: vec![old, PaneNode::Leaf(new)],
                    ratios: vec![0.5, 0.5],
                    bounds: Rc::new(Cell::new(Bounds::default())),
                };
                true
            }
            PaneNode::Leaf(_) => false,
            PaneNode::Split {
                axis: a,
                children,
                ratios,
                ..
            } => {
                // Same-axis split: add a sibling instead of nesting, and
                // share the row (or column) out evenly, so splitting again
                // and again tiles instead of halving the last pane.
                if *a == axis {
                    if let Some(i) = children
                        .iter()
                        .position(|c| matches!(c, PaneNode::Leaf(v) if v.entity_id() == target))
                    {
                        children.insert(i + 1, PaneNode::Leaf(new));
                        let n = children.len();
                        *ratios = vec![1.0 / n as f32; n];
                        return true;
                    }
                }
                for c in children.iter_mut() {
                    if c.contains(target) {
                        return c.split(target, axis, new);
                    }
                }
                false
            }
        }
    }

    /// Remove a leaf. Returns false when the tree would become empty.
    pub fn remove(&mut self, target: EntityId) -> bool {
        match self {
            PaneNode::Leaf(v) => v.entity_id() != target,
            PaneNode::Split {
                children, ratios, ..
            } => {
                if let Some(i) = children
                    .iter()
                    .position(|c| matches!(c, PaneNode::Leaf(v) if v.entity_id() == target))
                {
                    let r = ratios.remove(i);
                    children.remove(i);
                    // Give the freed space to the neighbours proportionally.
                    let total: f32 = ratios.iter().sum();
                    if total > 0.0 {
                        for x in ratios.iter_mut() {
                            *x += r * (*x / total);
                        }
                    }
                } else {
                    for c in children.iter_mut() {
                        if c.contains(target) {
                            if !c.remove(target) {
                                return false;
                            }
                            break;
                        }
                    }
                }
                if children.is_empty() {
                    return false;
                }
                if children.len() == 1 {
                    let only = children.remove(0);
                    *self = only;
                }
                true
            }
        }
    }

    /// Find the neighbouring leaf in a direction using laid-out geometry.
    pub fn neighbor(
        &self,
        from: EntityId,
        dir: Dir,
        bounds_of: &dyn Fn(&Entity<TerminalView>) -> Bounds<Pixels>,
    ) -> Option<Entity<TerminalView>> {
        let leaves = self.leaves();
        let src = leaves.iter().find(|l| l.entity_id() == from)?;
        let sb = bounds_of(src);
        let center = sb.center();
        leaves
            .iter()
            .filter(|l| l.entity_id() != from)
            .filter_map(|l| {
                let b = bounds_of(l);
                let ok = match dir {
                    Dir::Left => b.right() <= sb.left() + Pixels::from(2.0),
                    Dir::Right => b.left() >= sb.right() - Pixels::from(2.0),
                    Dir::Up => b.bottom() <= sb.top() + Pixels::from(2.0),
                    Dir::Down => b.top() >= sb.bottom() - Pixels::from(2.0),
                };
                if !ok {
                    return None;
                }
                let c = b.center();
                let dx = f32::from(c.x - center.x);
                let dy = f32::from(c.y - center.y);
                // Prefer panes aligned with the source on the cross axis.
                let d = match dir {
                    Dir::Left | Dir::Right => dx.abs() + dy.abs() * 2.0,
                    Dir::Up | Dir::Down => dy.abs() + dx.abs() * 2.0,
                };
                Some((d, l.clone()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, l)| l)
    }

    /// Mutable access to a split's ratios by path.
    pub fn split_at_path(&mut self, path: &[usize]) -> Option<&mut PaneNode> {
        let mut node = self;
        for &i in path {
            match node {
                PaneNode::Split { children, .. } => node = children.get_mut(i)?,
                PaneNode::Leaf(_) => return None,
            }
        }
        Some(node)
    }

    /// Reset all split ratios to equal sizes.
    pub fn equalize(&mut self) {
        if let PaneNode::Split {
            children, ratios, ..
        } = self
        {
            let n = children.len() as f32;
            ratios.iter_mut().for_each(|r| *r = 1.0 / n);
            children.iter_mut().for_each(|c| c.equalize());
        }
    }
}

/// Adjacent narrow panes can share less than 10% of a large split.
/// Avoid an inverted clamp range and keep both panes reachable.
pub(super) fn clamp_split(proposed: f32, pair: f32) -> f32 {
    let min = 0.05_f32.min(pair * 0.25);
    proposed.clamp(min, pair - min)
}

#[cfg(test)]
mod tests {
    #[test]
    fn tiny_splits_cannot_invert_or_disappear() {
        for pair in [0.002, 0.09, 0.1, 0.25, 1.] {
            for request in [-1., 0., 0.5, 2.] {
                let result = super::clamp_split(request, pair);
                assert!(result > 0. && result < pair);
            }
        }
    }
}
