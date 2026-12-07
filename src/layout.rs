//! Drzewo układu paneli (split screen) z limitem siatki 2×2.
//! Port logiki `findNodeAndParent / canSplit / removeFileFromLayout / handleDropOnPane`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir { Row, Column }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pos { Left, Right, Top, Bottom, Center }

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Leaf(String),
    Split { dir: Dir, ratio: f32, a: Box<Node>, b: Box<Node> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub root: Option<Node>,
}

impl Node {
    fn contains(&self, name: &str) -> bool {
        match self {
            Node::Leaf(n) => n == name,
            Node::Split { a, b, .. } => a.contains(name) || b.contains(name),
        }
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Node::Leaf(n) => out.push(n),
            Node::Split { a, b, .. } => { a.collect(out); b.collect(out); }
        }
    }

    fn rename(&mut self, old: &str, new: &str) {
        match self {
            Node::Leaf(n) if n == old => *n = new.to_string(),
            Node::Leaf(_) => {}
            Node::Split { a, b, .. } => { a.rename(old, new); b.rename(old, new); }
        }
    }

    /// Usuwa liść; rodzic zastępowany jest rodzeństwem. Zwraca `true`, gdy usunięto
    /// ten węzeł sam (korzeń-liść).
    fn remove(&mut self, name: &str) -> bool {
        match self {
            Node::Leaf(n) => n == name,
            Node::Split { a, b, .. } => {
                let a_leaf = matches!(&**a, Node::Leaf(n) if n == name);
                let b_leaf = matches!(&**b, Node::Leaf(n) if n == name);
                if a_leaf || b_leaf {
                    let sibling = if a_leaf { std::mem::replace(&mut **b, Node::Leaf(String::new())) }
                                  else { std::mem::replace(&mut **a, Node::Leaf(String::new())) };
                    *self = match sibling {
                        Node::Split { dir, a, b, .. } => Node::Split { dir, ratio: 0.5, a, b },
                        leaf => leaf,
                    };
                    false
                } else {
                    a.remove(name);
                    b.remove(name);
                    false
                }
            }
        }
    }

    fn find_leaf_mut(&mut self, name: &str) -> Option<&mut Node> {
        match self {
            Node::Leaf(n) if n == name => Some(self),
            Node::Leaf(_) => None,
            Node::Split { a, b, .. } => {
                if a.contains(name) { a.find_leaf_mut(name) } else { b.find_leaf_mut(name) }
            }
        }
    }
}

impl Layout {
    pub fn single(name: &str) -> Self { Self { root: Some(Node::Leaf(name.to_string())) } }
    pub fn has(&self, name: &str) -> bool { self.root.as_ref().is_some_and(|r| r.contains(name)) }

    pub fn files(&self) -> Vec<&str> {
        let mut v = vec![];
        if let Some(r) = &self.root { r.collect(&mut v); }
        v
    }

    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(r) = &mut self.root { r.rename(old, new); }
    }

    pub fn remove(&mut self, name: &str) {
        if let Some(r) = &mut self.root {
            if r.remove(name) { self.root = None; }
        }
    }

    pub fn maximize(&mut self, name: &str) { self.root = Some(Node::Leaf(name.to_string())); }

    /// Czy `target` wolno podzielić w danym kierunku (maks. siatka 2×2).
    pub fn can_split(&self, target: &str, pos: Pos) -> bool {
        match &self.root {
            None => false,
            Some(Node::Leaf(_)) => true,
            Some(Node::Split { dir, a, b, .. }) => {
                let direct_child = matches!(&**a, Node::Leaf(n) if n == target)
                    || matches!(&**b, Node::Leaf(n) if n == target);
                match (dir, pos) {
                    (Dir::Row, Pos::Top | Pos::Bottom) => direct_child,
                    (Dir::Column, Pos::Left | Pos::Right) => direct_child,
                    _ => false,
                }
            }
        }
    }

    /// Upuszczenie pliku na panel. Zwraca `true`, jeśli układ się zmienił.
    /// (Ulepszenie względem oryginału: nieudane upuszczenie niczego nie usuwa z układu.)
    pub fn drop_on(&mut self, target: &str, dragged: &str, pos: Pos) -> bool {
        if target == dragged { return false; }
        let mut next = self.clone();
        next.remove(dragged);
        let Some(root) = next.root.as_mut() else { return false };
        if !root.contains(target) { return false; }
        if pos == Pos::Center {
            if let Some(Node::Leaf(n)) = root.find_leaf_mut(target) { *n = dragged.to_string(); }
        } else {
            if !next.can_split(target, pos) { return false; }
            let root = next.root.as_mut().unwrap();
            let Some(node) = root.find_leaf_mut(target) else { return false };
            let original = Box::new(Node::Leaf(target.to_string()));
            let dragged_leaf = Box::new(Node::Leaf(dragged.to_string()));
            let (dir, a, b) = match pos {
                Pos::Left => (Dir::Row, dragged_leaf, original),
                Pos::Right => (Dir::Row, original, dragged_leaf),
                Pos::Top => (Dir::Column, dragged_leaf, original),
                _ => (Dir::Column, original, dragged_leaf),
            };
            *node = Node::Split { dir, ratio: 0.5, a, b };
        }
        *self = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_limit_2x2() {
        let mut l = Layout::single("a");
        assert!(l.drop_on("a", "b", Pos::Right));      // [a | b]
        assert!(!l.drop_on("a", "c", Pos::Left));      // trzeci obok siebie – nie
        assert!(l.drop_on("a", "c", Pos::Bottom));     // a nad c
        assert!(l.drop_on("b", "d", Pos::Top));        // d nad b => 2x2
        assert_eq!(l.files().len(), 4);
        assert!(!l.drop_on("a", "e", Pos::Top));       // piąty – nie
    }

    #[test]
    fn remove_collapses_parent() {
        let mut l = Layout::single("a");
        l.drop_on("a", "b", Pos::Right);
        l.remove("a");
        assert_eq!(l.root, Some(Node::Leaf("b".into())));
        l.remove("b");
        assert_eq!(l.root, None);
    }

    #[test]
    fn center_replaces_and_failed_drop_keeps_layout() {
        let mut l = Layout::single("a");
        l.drop_on("a", "b", Pos::Right);
        assert!(l.drop_on("a", "c", Pos::Center));
        assert_eq!(l.files(), vec!["c", "b"]);
        let before = l.clone();
        assert!(!l.drop_on("c", "d", Pos::Left));
        assert_eq!(l, before);
    }
}
