//! Distribución de los paneles de lectura: un árbol de divisiones, como
//! las ventanas de vim. Las hojas son índices de `App::panes`.

use ratatui::layout::{Constraint, Layout, Rect};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    /// Uno al lado del otro (`Ctrl-w v`).
    Row,
    /// Uno encima del otro (`Ctrl-w s`).
    Col,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Node {
    Leaf(usize),
    Split(Dir, Vec<Node>),
}

impl Default for Node {
    fn default() -> Node {
        Node::Leaf(0)
    }
}

impl Node {
    /// `n` paneles uno al lado del otro.
    pub fn row(n: usize) -> Node {
        if n <= 1 {
            Node::Leaf(0)
        } else {
            Node::Split(Dir::Row, (0..n).map(Node::Leaf).collect())
        }
    }

    fn shift(&mut self, from: usize, up: bool) {
        match self {
            Node::Leaf(i) if *i >= from => {
                if up {
                    *i += 1
                } else {
                    *i -= 1
                }
            }
            Node::Leaf(_) => {}
            Node::Split(_, kids) => kids.iter_mut().for_each(|k| k.shift(from, up)),
        }
    }

    /// Divide el panel `target` en la dirección `dir`; el nuevo panel
    /// (índice `target + 1`) queda a la derecha o debajo.
    pub fn split(&mut self, target: usize, dir: Dir) {
        self.shift(target + 1, true);
        self.insert(target, dir);
    }

    fn insert(&mut self, target: usize, dir: Dir) -> bool {
        match self {
            Node::Leaf(i) if *i == target => {
                *self = Node::Split(dir, vec![Node::Leaf(target), Node::Leaf(target + 1)]);
                true
            }
            Node::Leaf(_) => false,
            Node::Split(d, kids) => {
                if *d == dir
                    && let Some(at) = kids.iter().position(|k| *k == Node::Leaf(target))
                {
                    kids.insert(at + 1, Node::Leaf(target + 1));
                    return true;
                }
                kids.iter_mut().any(|k| k.insert(target, dir))
            }
        }
    }

    /// Quita el panel `idx` y renumera los siguientes.
    pub fn remove(&mut self, idx: usize) {
        self.drop_leaf(idx);
        self.shift(idx + 1, false);
        self.collapse();
    }

    fn drop_leaf(&mut self, idx: usize) {
        if let Node::Split(_, kids) = self {
            kids.retain(|k| *k != Node::Leaf(idx));
            kids.iter_mut().for_each(|k| k.drop_leaf(idx));
        }
    }

    /// Las divisiones con un solo hijo se reemplazan por ese hijo, y las
    /// vacías desaparecen.
    fn collapse(&mut self) {
        if let Node::Split(dir, kids) = self {
            kids.iter_mut().for_each(Node::collapse);
            kids.retain(|k| !matches!(k, Node::Split(_, v) if v.is_empty()));
            // Una división dentro de otra con la misma dirección se aplana.
            let d = *dir;
            let mut flat = Vec::new();
            for k in kids.drain(..) {
                match k {
                    Node::Split(kd, v) if kd == d => flat.extend(v),
                    k => flat.push(k),
                }
            }
            *kids = flat;
            if kids.len() == 1 {
                *self = kids.pop().unwrap();
            }
        }
    }

    /// Texto para `state.txt`: `2`, `r(0,1)`, `c(0,r(1,2))`… (`r` al lado,
    /// `c` encima).
    pub fn encode(&self) -> String {
        match self {
            Node::Leaf(i) => i.to_string(),
            Node::Split(dir, kids) => {
                let kids: Vec<String> = kids.iter().map(Node::encode).collect();
                format!("{}({})", if *dir == Dir::Row { 'r' } else { 'c' }, kids.join(","))
            }
        }
    }

    /// Lee lo que da `encode`. Solo vale si sus hojas son exactamente los
    /// paneles `0..n`.
    pub fn decode(s: &str, n: usize) -> Option<Node> {
        fn node(s: &mut &str) -> Option<Node> {
            *s = s.trim_start();
            let dir = match s.chars().next()? {
                'r' => Dir::Row,
                'c' => Dir::Col,
                _ => {
                    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
                    let i = s[..end].parse().ok()?;
                    *s = &s[end..];
                    return Some(Node::Leaf(i));
                }
            };
            *s = s[1..].strip_prefix('(')?;
            let mut kids = Vec::new();
            loop {
                kids.push(node(s)?);
                *s = s.trim_start();
                match s.chars().next()? {
                    ',' => *s = &s[1..],
                    ')' => {
                        *s = &s[1..];
                        break;
                    }
                    _ => return None,
                }
            }
            (kids.len() >= 2).then_some(Node::Split(dir, kids))
        }
        let mut rest = s;
        let tree = node(&mut rest)?;
        if !rest.trim().is_empty() {
            return None;
        }
        let mut leaves = Vec::new();
        tree.leaves(&mut leaves);
        leaves.sort_unstable();
        (leaves == (0..n).collect::<Vec<_>>()).then_some(tree)
    }

    fn leaves(&self, out: &mut Vec<usize>) {
        match self {
            Node::Leaf(i) => out.push(*i),
            Node::Split(_, kids) => kids.iter().for_each(|k| k.leaves(out)),
        }
    }

    /// Rectángulo de cada panel dentro de `area`, por índice.
    pub fn rects(&self, area: Rect, n: usize) -> Vec<Rect> {
        let mut out = vec![Rect::default(); n];
        self.place(area, &mut out);
        out
    }

    fn place(&self, area: Rect, out: &mut [Rect]) {
        match self {
            Node::Leaf(i) => {
                if let Some(r) = out.get_mut(*i) {
                    *r = area;
                }
            }
            Node::Split(dir, kids) => {
                let n = kids.len() as u32;
                let cons = (0..n).map(|_| Constraint::Ratio(1, n));
                let areas = match dir {
                    Dir::Row => Layout::horizontal(cons).split(area),
                    Dir::Col => Layout::vertical(cons).split(area),
                };
                for (k, a) in kids.iter().zip(areas.iter()) {
                    k.place(*a, out);
                }
            }
        }
    }
}

/// Panel vecino de `cur` en la dirección dada (`h`, `j`, `k`, `l`), según
/// su posición en pantalla.
pub fn neighbor(rects: &[Rect], cur: usize, dir: char) -> Option<usize> {
    let c = *rects.get(cur)?;
    let overlap = |a0: u16, a1: u16, b0: u16, b1: u16| a0.max(b0) < a1.min(b1);
    rects
        .iter()
        .enumerate()
        .filter(|&(i, r)| {
            i != cur
                && match dir {
                    'h' => r.right() <= c.x && overlap(r.y, r.bottom(), c.y, c.bottom()),
                    'l' => r.x >= c.right() && overlap(r.y, r.bottom(), c.y, c.bottom()),
                    'k' => r.bottom() <= c.y && overlap(r.x, r.right(), c.x, c.right()),
                    'j' => r.y >= c.bottom() && overlap(r.x, r.right(), c.x, c.right()),
                    _ => false,
                }
        })
        .min_by_key(|&(_, r)| match dir {
            'h' => (c.x - r.right(), r.y.abs_diff(c.y)),
            'l' => (r.x - c.right(), r.y.abs_diff(c.y)),
            'k' => (c.y - r.bottom(), r.x.abs_diff(c.x)),
            _ => (r.y - c.bottom(), r.x.abs_diff(c.x)),
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_remove() {
        let mut n = Node::Leaf(0);
        n.split(0, Dir::Row); // 0 | 1
        n.split(0, Dir::Col); // (0 / 1) | 2
        assert_eq!(
            n,
            Node::Split(Dir::Row, vec![Node::Split(Dir::Col, vec![Node::Leaf(0), Node::Leaf(1)]), Node::Leaf(2)])
        );
        n.remove(0); // 0 | 1
        assert_eq!(n, Node::row(2));
        n.remove(1);
        assert_eq!(n, Node::Leaf(0));
    }

    #[test]
    fn encode_roundtrip() {
        let mut n = Node::Leaf(0);
        n.split(0, Dir::Col);
        n.split(1, Dir::Row); // 0 / (1 | 2)
        let s = n.encode();
        assert_eq!(s, "c(0,r(1,2))");
        assert_eq!(Node::decode(&s, 3), Some(n));
        assert_eq!(Node::decode("0", 1), Some(Node::Leaf(0)));
        // Hojas que no son 0..n, o texto roto.
        assert_eq!(Node::decode("c(0,1)", 3), None);
        assert_eq!(Node::decode("c(0,0)", 2), None);
        assert_eq!(Node::decode("c(0,1", 2), None);
        assert_eq!(Node::decode("c(0)", 1), None);
    }

    #[test]
    fn neighbors_by_geometry() {
        let mut n = Node::Leaf(0);
        n.split(0, Dir::Row);
        n.split(1, Dir::Col); // 0 | (1 / 2)
        let r = n.rects(Rect::new(0, 0, 80, 20), 3);
        assert_eq!(neighbor(&r, 0, 'l'), Some(1));
        assert_eq!(neighbor(&r, 1, 'j'), Some(2));
        assert_eq!(neighbor(&r, 2, 'h'), Some(0));
        assert_eq!(neighbor(&r, 0, 'h'), None);
    }
}
