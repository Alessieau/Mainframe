use mainframe_core::{Direction, MonitorOrientation, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    Horizontal, // Side-by-side (left | right)
    Vertical,   // Stacked (top / bottom)
}

#[derive(Debug, Clone)]
pub enum BspNode {
    Leaf {
        hwnd: isize,
    },
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<BspNode>,
        second: Box<BspNode>,
    },
}

/// Orientation-aware binary space partitioning tree per (monitor, profile, space).
#[derive(Debug, Clone, Default)]
pub struct LayoutTree {
    pub root: Option<BspNode>,
    pub default_orientation: Option<MonitorOrientation>,
}

impl LayoutTree {
    pub fn new(orientation: MonitorOrientation) -> Self {
        Self {
            root: None,
            default_orientation: Some(orientation),
        }
    }

    pub fn windows(&self) -> Vec<isize> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            collect_leaves(root, &mut out);
        }
        out
    }

    pub fn contains(&self, hwnd: isize) -> bool {
        self.windows().contains(&hwnd)
    }

    pub fn insert(&mut self, hwnd: isize, orientation: MonitorOrientation) {
        if self.contains(hwnd) {
            return;
        }
        let initial_dir = match orientation {
            MonitorOrientation::Landscape => SplitDirection::Horizontal,
            MonitorOrientation::Portrait => SplitDirection::Vertical,
        };
        match self.root.take() {
            None => self.root = Some(BspNode::Leaf { hwnd }),
            Some(node) => {
                self.root = Some(insert_balanced(node, hwnd, initial_dir));
            }
        }
    }

    pub fn remove(&mut self, hwnd: isize) -> bool {
        let Some(root) = self.root.take() else {
            return false;
        };
        let (next, removed) = remove_node(root, hwnd);
        self.root = next;
        removed
    }

    /// Computes final pixel rectangles for every window in the BSP tree with uniform inner gaps.
    pub fn compute_rects(&self, area: Rect, inner_gap: i32) -> Vec<(isize, Rect)> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            layout_node(root, area, inner_gap, &mut out);
        }
        out
    }

    pub fn swap(&mut self, a: isize, b: isize) -> bool {
        if a == b || !self.contains(a) || !self.contains(b) {
            return false;
        }
        if let Some(root) = &mut self.root {
            swap_leaves(root, a, b);
            true
        } else {
            false
        }
    }

    /// Finds the nearest tiled neighbor window in the given geometric direction.
    pub fn neighbor_in_direction(
        &self,
        area: Rect,
        inner_gap: i32,
        focused: isize,
        dir: Direction,
    ) -> Option<isize> {
        let rects = self.compute_rects(area, inner_gap);
        let (_, src) = rects.iter().find(|(h, _)| *h == focused)?;
        let (sx, sy) = src.center();

        rects
            .iter()
            .filter(|(h, _)| *h != focused)
            .filter_map(|(h, r)| {
                let (cx, cy) = r.center();
                let dx = cx - sx;
                let dy = cy - sy;
                let matches = match dir {
                    Direction::Left => dx < 0,
                    Direction::Right => dx > 0,
                    Direction::Up => dy < 0,
                    Direction::Down => dy > 0,
                };
                if !matches {
                    return None;
                }
                // Bias primary axis distance so aligned windows win over diagonal ones.
                let score = match dir {
                    Direction::Left | Direction::Right => dx.abs() + dy.abs() * 3,
                    Direction::Up | Direction::Down => dy.abs() + dx.abs() * 3,
                };
                Some((*h, score))
            })
            .min_by_key(|(_, score)| *score)
            .map(|(h, _)| h)
    }
}

fn collect_leaves(node: &BspNode, out: &mut Vec<isize>) {
    match node {
        BspNode::Leaf { hwnd } => out.push(*hwnd),
        BspNode::Split { first, second, .. } => {
            collect_leaves(first, out);
            collect_leaves(second, out);
        }
    }
}

fn leaf_count(node: &BspNode) -> usize {
    match node {
        BspNode::Leaf { .. } => 1,
        BspNode::Split { first, second, .. } => leaf_count(first) + leaf_count(second),
    }
}

fn insert_balanced(node: BspNode, hwnd: isize, dir: SplitDirection) -> BspNode {
    let flipped = match dir {
        SplitDirection::Horizontal => SplitDirection::Vertical,
        SplitDirection::Vertical => SplitDirection::Horizontal,
    };

    match node {
        BspNode::Leaf { hwnd: existing } => BspNode::Split {
            direction: dir,
            ratio: 0.52,
            first: Box::new(BspNode::Leaf { hwnd: existing }),
            second: Box::new(BspNode::Leaf { hwnd }),
        },
        BspNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            if leaf_count(&second) <= leaf_count(&first) {
                let new_second = insert_balanced(*second, hwnd, flipped);
                BspNode::Split {
                    direction,
                    ratio,
                    first,
                    second: Box::new(new_second),
                }
            } else {
                let new_first = insert_balanced(*first, hwnd, flipped);
                BspNode::Split {
                    direction,
                    ratio,
                    first: Box::new(new_first),
                    second,
                }
            }
        }
    }
}

fn remove_node(node: BspNode, target: isize) -> (Option<BspNode>, bool) {
    match node {
        BspNode::Leaf { hwnd } => {
            if hwnd == target {
                (None, true)
            } else {
                (Some(BspNode::Leaf { hwnd }), false)
            }
        }
        BspNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let (f_next, removed_f) = remove_node(*first, target);
            if removed_f {
                return match f_next {
                    Some(f) => (
                        Some(BspNode::Split {
                            direction,
                            ratio,
                            first: Box::new(f),
                            second,
                        }),
                        true,
                    ),
                    None => (Some(*second), true),
                };
            }
            let (s_next, removed_s) = remove_node(*second, target);
            if removed_s {
                return match s_next {
                    Some(s) => (
                        Some(BspNode::Split {
                            direction,
                            ratio,
                            first: Box::new(f_next.unwrap()),
                            second: Box::new(s),
                        }),
                        true,
                    ),
                    None => (f_next, true),
                };
            }
            (
                Some(BspNode::Split {
                    direction,
                    ratio,
                    first: Box::new(f_next.unwrap()),
                    second: Box::new(s_next.unwrap()),
                }),
                false,
            )
        }
    }
}

fn swap_leaves(node: &mut BspNode, a: isize, b: isize) {
    match node {
        BspNode::Leaf { hwnd } => {
            if *hwnd == a {
                *hwnd = b;
            } else if *hwnd == b {
                *hwnd = a;
            }
        }
        BspNode::Split { first, second, .. } => {
            swap_leaves(first, a, b);
            swap_leaves(second, a, b);
        }
    }
}

fn layout_node(node: &BspNode, area: Rect, gap: i32, out: &mut Vec<(isize, Rect)>) {
    match node {
        BspNode::Leaf { hwnd } => out.push((*hwnd, area)),
        BspNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let half_gap = gap / 2;
            match direction {
                SplitDirection::Horizontal => {
                    let split_w = ((area.width - gap) as f32 * ratio).round() as i32;
                    let left = Rect::new(area.x, area.y, split_w.max(100), area.height);
                    let right_x = area.x + split_w + gap;
                    let right = Rect::new(
                        right_x,
                        area.y,
                        (area.right() - right_x).max(100),
                        area.height,
                    );
                    let _ = half_gap;
                    layout_node(first, left, gap, out);
                    layout_node(second, right, gap, out);
                }
                SplitDirection::Vertical => {
                    let split_h = ((area.height - gap) as f32 * ratio).round() as i32;
                    let top = Rect::new(area.x, area.y, area.width, split_h.max(80));
                    let bottom_y = area.y + split_h + gap;
                    let bottom = Rect::new(
                        area.x,
                        bottom_y,
                        area.width,
                        (area.bottom() - bottom_y).max(80),
                    );
                    layout_node(first, top, gap, out);
                    layout_node(second, bottom, gap, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_monitor_splits_vertically_first() {
        let mut tree = LayoutTree::new(MonitorOrientation::Portrait);
        tree.insert(1, MonitorOrientation::Portrait);
        tree.insert(2, MonitorOrientation::Portrait);

        // Portrait secondary monitor with negative Y offset
        let area = Rect::new(1930, -505, 1060, 1848);
        let rects = tree.compute_rects(area, 8);
        assert_eq!(rects.len(), 2);

        let (_, top) = rects[0];
        let (_, bottom) = rects[1];
        assert_eq!(top.x, bottom.x);
        assert_eq!(top.width, 1060);
        assert!(top.bottom() < bottom.y);
        assert_eq!(
            tree.neighbor_in_direction(area, 8, 1, Direction::Down),
            Some(2)
        );
    }

    #[test]
    fn landscape_monitor_splits_horizontally_first_and_navigates() {
        let mut tree = LayoutTree::new(MonitorOrientation::Landscape);
        tree.insert(10, MonitorOrientation::Landscape);
        tree.insert(20, MonitorOrientation::Landscape);
        tree.insert(30, MonitorOrientation::Landscape);

        let area = Rect::new(10, 62, 1900, 1008);
        let rects = tree.compute_rects(area, 8);
        assert_eq!(rects.len(), 3);
        assert_eq!(
            tree.neighbor_in_direction(area, 8, 10, Direction::Right),
            Some(20)
        );

        assert!(tree.swap(10, 30));
        let swapped = tree.windows();
        assert_eq!(swapped, vec![30, 20, 10]);

        assert!(tree.remove(20));
        assert_eq!(tree.windows(), vec![30, 10]);
    }
}
