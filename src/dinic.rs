// Taken from: https://raw.githubusercontent.com/ngtkana/ac-adapter-rs/refs/heads/main/libs/dinic/src/lib.rs

use std::{
    collections::VecDeque,
    fmt::{self, Debug, Formatter},
    iter::Sum,
    ops::{Add, AddAssign, Sub, SubAssign},
};

pub trait Value:
    Copy + Ord + Debug + Add<Output = Self> + AddAssign + Sub<Output = Self> + SubAssign + Sum
{
    fn zero() -> Self;
    fn infinity() -> Self;
}

#[derive(Clone, PartialEq)]
pub struct Dinic<T> {
    res: Vec<Vec<__ResidualEdge<T>>>,
    pos: Vec<__EdgeIndexer>,
}

impl<T> Dinic<T>
where
    T: Value,
{
    pub fn new(n: usize) -> Self {
        Self {
            res: vec![Vec::new(); n],
            pos: Vec::new(),
        }
    }

    pub fn add_edge(&mut self, from: usize, to: usize, cap: T) -> EdgeKey {
        assert!(
            from < self.res.len() || to < self.res.len(),
            "`Dinic::add_edge` is called with from = {}, to = {}, but the number of verticies is \
             {}",
            from,
            to,
            self.res.len()
        );
        assert!(
            T::zero() <= cap,
            "`Dinic::add_edge` is called with a negative `cap`"
        );
        let size_from = self.res[from].len();
        let size_to = if from == to {
            self.res[to].len() + 1
        } else {
            self.res[to].len()
        };
        let edge_key = self.pos.len();
        self.pos.push(__EdgeIndexer {
            from,
            index: size_from,
        });
        self.res[from].push(__ResidualEdge {
            to,
            cap,
            rev: size_to,
        });
        self.res[to].push(__ResidualEdge {
            to: from,
            cap: T::zero(),
            rev: size_from,
        });
        EdgeKey(edge_key)
    }

    pub fn flow(&mut self, s: usize, t: usize) -> T {
        assert!(
            s < self.res.len() && t < self.res.len(),
            "`Dinic::flow` is called with `s` = {}, `t` = {}, while the number of vertices is {}",
            s,
            t,
            self.res.len()
        );
        dinic_impl(&mut self.res, s, t, T::infinity())
    }

    pub fn min_cut(&self, s: usize) -> Vec<bool> {
        let mut visited = vec![false; self.res.len()];
        let mut queue = VecDeque::from(vec![s]);
        while let Some(from) = queue.pop_front() {
            visited[from] = true;
            queue.extend(
                self.res[from]
                    .iter()
                    .copied()
                    .filter(|&__ResidualEdge { to, cap, .. }| {
                        cap != T::zero() && !std::mem::replace(&mut visited[to], true)
                    })
                    .map(|__ResidualEdge { to, .. }| to),
            );
        }
        visited
    }

    pub fn get_network(&self) -> Vec<Vec<Edge<T>>> {
        let mut network = vec![Vec::new(); self.res.len()];
        self.pos
            .iter()
            .map(|&edge_indexer| self.restore_edge(edge_indexer))
            .for_each(|edge| network[edge.from].push(edge));
        network
    }

    fn restore_edge(&self, edge_indexer: __EdgeIndexer) -> Edge<T> {
        let __EdgeIndexer { from, index } = edge_indexer;
        let __ResidualEdge { to, cap, rev } = self.res[from][index];
        let rev = self.res[to][rev];
        Edge {
            from,
            to,
            cap: cap + rev.cap,
            flow: rev.cap,
        }
    }
}

impl<T: Value> Debug for Dinic<T> {
    fn fmt(&self, w: &mut Formatter<'_>) -> fmt::Result {
        write!(w, "{:?}", self.get_network())
    }
}

#[derive(Clone, PartialEq, Copy, Eq)]
pub struct Edge<T> {
    pub from: usize,
    pub to: usize,
    pub cap: T,
    pub flow: T,
}

impl<T: Debug> Debug for Edge<T> {
    fn fmt(&self, w: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            from,
            to,
            cap,
            flow,
        } = self;
        write!(
            w,
            // \x1b[1m: bold, \1b[m: cancel
            "{from}->{to}(\x1b[01m{flow:?}\x1b[m/\x1b[01m{cap:?}\x1b[m)",
        )
    }
}

#[derive(Debug, Clone, PartialEq, Copy, Eq)]
pub struct EdgeKey(usize);

fn dinic_impl<T>(res: &mut [Vec<__ResidualEdge<T>>], s: usize, t: usize, flow_limit: T) -> T
where
    T: Value,
{
    assert_ne!(s, t);
    let mut flow = T::zero();
    loop {
        let mut label = vec![u32::MAX; res.len()];
        label[s] = 0;
        let mut queue = VecDeque::from(vec![s]);
        while let Some(from) = queue.pop_front() {
            for &__ResidualEdge { to, cap, .. } in &res[from] {
                if cap == T::zero() || label[to] != u32::MAX {
                    continue;
                }
                label[to] = label[from] + 1;
                queue.push_back(to);
            }
        }
        if label[t] == u32::MAX {
            return flow;
        }
        let mut cur = vec![0; res.len()];
        cur[t] = res[t].len();
        'PRIMAL_STEP: loop {
            let mut path = Vec::<(usize, usize)>::new();
            'FIND_AUGUMENTING_PATH: loop {
                let from = path.last().map_or(s, |&(x, i)| res[x][i].to);
                loop {
                    if let Some(&__ResidualEdge { to, cap, .. }) = res[from].get(cur[from]) {
                        if cap == T::zero() || label[from] + 1 != label[to] {
                            cur[from] += 1;
                        } else {
                            path.push((from, cur[from]));
                            break;
                        }
                    } else if from == s {
                        break 'PRIMAL_STEP;
                    } else if from == t {
                        break 'FIND_AUGUMENTING_PATH;
                    } else {
                        path.pop().unwrap();
                        let from = path.last().map_or(s, |&(x, i)| res[x][i].to);
                        cur[from] += 1;
                        break;
                    }
                }
            }
            let aug = path
                .iter()
                .map(|&(x, i)| res[x][i].cap)
                .min()
                .unwrap()
                .min(flow_limit - flow);
            if aug == T::zero() {
                return flow;
            }
            flow += aug;
            for (from, i) in path {
                let __ResidualEdge { to, rev, .. } = res[from][i];
                res[from][i].cap -= aug;
                res[to][rev].cap += aug;
            }
        }
    }
}

macro_rules! impl_value {
    ($($T:ident),* $(,)?) => {$(
        impl Value for $T {
            fn zero() -> Self {
                0
            }
            fn infinity() -> Self {
                $T::MAX
            }
        }
    )*}
}

impl_value! {
    u8, u16, u32, u64, u128, usize,
    i8, i16, i32, i64, i128, isize,
}

#[derive(Debug, Clone, PartialEq, Copy)]
struct __ResidualEdge<T> {
    to: usize,
    cap: T,
    rev: usize,
}

#[derive(Debug, Clone, PartialEq, Copy)]
struct __EdgeIndexer {
    from: usize,
    index: usize,
}
