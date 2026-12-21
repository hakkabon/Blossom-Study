use super::*;

impl MicaliVazirani {
    pub(super) fn rewind_ddfs_steps(&mut self) {
        for index in 0..self.ddfs_advances.len() {
            let vertex = self.ddfs_advances[index];
            self.ddfs_pred_ptr[vertex] -= 1;
        }
        self.ddfs_advances.clear();
    }

    pub(super) fn augmenting_path_result(
        &self,
        graph: &Graph,
        bridge_index: usize,
        path: Vec<usize>,
    ) -> DdfsResult {
        let edge = &graph.edges[bridge_index];
        let (left_path, right_path) = self.path_halves_around_bridge(&path, edge.u, edge.v);
        DdfsResult::AugmentingPath {
            bridge_edge: bridge_index,
            root_left: *left_path.last().expect("certified path has a left root"),
            root_right: *right_path.last().expect("certified path has a right root"),
            left_path,
            right_path,
        }
    }

    /// Check the explicit odd cycle before treating it as a contracted petal.
    /// In particular, a DSU representative sequence that skips internal edges
    /// of a nested blossom is *not* silently accepted as a cycle in G.
    pub(super) fn valid_petal_cycle(
        &self,
        graph: &Graph,
        bridge_index: usize,
        base: usize,
        cycle: &[usize],
    ) -> bool {
        if cycle.len() < 3 || cycle.len().is_multiple_of(2) || !cycle.contains(&base) {
            return false;
        }
        let mut seen = vec![false; graph.n];
        for &vertex in cycle {
            if vertex >= graph.n || seen[vertex] {
                return false;
            }
            seen[vertex] = true;
        }
        let bridge = &graph.edges[bridge_index];
        let mut contains_bridge = false;
        for i in 0..cycle.len() {
            let u = cycle[i];
            let v = cycle[(i + 1) % cycle.len()];
            let edge_exists = if self.mate[u] == Some(v) {
                self.mate_edge[u].is_some()
            } else {
                graph.is_adjacent(u, v)
            };
            if !edge_exists {
                return false;
            }
            if (u == bridge.u && v == bridge.v) || (u == bridge.v && v == bridge.u) {
                contains_bridge = true;
            }
            // Every non-base vertex must have exactly one matched cycle edge;
            // the base may be matched outside the petal, but not within it.
            if u != base {
                let prev = cycle[(i + cycle.len() - 1) % cycle.len()];
                let matched_incident =
                    usize::from(self.mate[u] == Some(prev)) + usize::from(self.mate[u] == Some(v));
                if matched_incident != 1 {
                    return false;
                }
            } else if self.mate[u] == Some(v)
                || self.mate[u] == Some(cycle[(i + cycle.len() - 1) % cycle.len()])
            {
                return false;
            }
        }
        contains_bridge
    }

    /// A quotient-graph DDFS can jump over the interior of an existing petal.
    /// Its representative sequence then is not an original-graph cycle. To
    /// certify the contraction, lift that sequence by looking for a concrete
    /// odd alternating cycle with the same base and bridge. This is a
    /// correctness-first reconstruction and can be expensive; it is not the
    /// incremental-tree/stack set-merging procedure of linear-time MV.
    pub(super) fn certified_petal_cycle(
        &mut self,
        graph: &Graph,
        bridge_index: usize,
        tenacity: usize,
        suggested_base: usize,
        representative_cycle: Vec<usize>,
    ) -> Option<(usize, Vec<usize>)> {
        // 1. Try suggested_base first
        if let Some(cycle) = self.try_certified_petal_cycle_with_base(
            graph,
            bridge_index,
            tenacity,
            suggested_base,
            &representative_cycle,
        ) {
            return Some((suggested_base, cycle));
        }

        // 2. Try candidate bases from representative_cycle
        for &cand in &representative_cycle {
            if self.search_budget.is_exhausted() {
                return None;
            }
            if cand != suggested_base
                && let Some(cycle) = self.try_certified_petal_cycle_with_base(
                    graph,
                    bridge_index,
                    tenacity,
                    cand,
                    &[],
                )
            {
                return Some((cand, cycle));
            }
        }

        // Note: The previous implementation had a third step that tried every
        // vertex in the graph (0..vertex_count) as a candidate base.  This
        // was removed because:
        //
        //   1. It multiplied the already-exponential `find_petal_cycle` DFS by
        //      O(n), making the total cost O(n × branching^depth).  For the
        //      nested_petal_length_nine test (n=10, depth=7), this was the
        //      primary cause of the algorithm hanging.
        //   2. A valid petal base must lie on the alternating tree path, which
        //      is captured by the suggested_base and representative_cycle
        //      candidates already tried above.  A base not on these paths
        //      would imply a nested-petal structure that requires recursive
        //      DDFS to discover — not a brute-force vertex scan.
        //   3. The proper fix for nested petals is to implement MV's recursive
        //      DDFS with incremental tree-based set merging, which discovers
        //      nested petal bases in O(E) per phase.  This is left as future
        //      algorithmic work.

        None
    }

    pub(super) fn try_certified_petal_cycle_with_base(
        &mut self,
        graph: &Graph,
        bridge_index: usize,
        tenacity: usize,
        base: usize,
        representative_cycle: &[usize],
    ) -> Option<Vec<usize>> {
        let base_distance = self.even_level[base]
            .or_else(|| self.min_level[base].filter(|&l| l.is_multiple_of(2)))?;
        let cycle_len = tenacity.checked_sub(base_distance.checked_mul(2)?)?;
        if cycle_len < 3 || cycle_len.is_multiple_of(2) || cycle_len > graph.n {
            return None;
        }
        if representative_cycle.len() == cycle_len
            && self.valid_petal_cycle(graph, bridge_index, base, representative_cycle)
        {
            return Some(representative_cycle.to_vec());
        }
        let mut seen = vec![false; graph.n];
        seen[base] = true;
        let mut path = vec![base];
        let mut search = PetalSearchContext {
            graph,
            bridge_index,
            base,
            seen: &mut seen,
            path: &mut path,
        };
        self.find_petal_cycle(&mut search, base, cycle_len, false)
    }

    pub(super) fn find_petal_cycle(
        &mut self,
        search: &mut PetalSearchContext<'_>,
        current: usize,
        edges_remaining: usize,
        expect_matched: bool,
    ) -> Option<Vec<usize>> {
        if !self.search_budget.consume() {
            return None;
        }
        let graph = search.graph;
        let bridge = &graph.edges[search.bridge_index];
        for &edge_index in graph.adj_edges(current) {
            if self.search_budget.is_exhausted() {
                return None;
            }
            let edge = &graph.edges[edge_index];
            let next = if edge.u == current { edge.v } else { edge.u };
            if (self.mate[current] == Some(next)) != expect_matched {
                continue;
            }
            if edges_remaining == 1 {
                if next != search.base {
                    continue;
                }
                let contains_bridge = search.path.windows(2).any(|pair| {
                    (pair[0] == bridge.u && pair[1] == bridge.v)
                        || (pair[0] == bridge.v && pair[1] == bridge.u)
                }) || (current == bridge.u && search.base == bridge.v)
                    || (current == bridge.v && search.base == bridge.u);
                if contains_bridge
                    && self.valid_petal_cycle(graph, search.bridge_index, search.base, search.path)
                {
                    return Some(search.path.clone());
                }
            } else if next != search.base && !search.seen[next] {
                search.seen[next] = true;
                search.path.push(next);
                if let Some(cycle) =
                    self.find_petal_cycle(search, next, edges_remaining - 1, !expect_matched)
                {
                    return Some(cycle);
                }
                search.path.pop();
                search.seen[next] = false;
            }
        }
        None
    }

    /// Independent certificate oracle, used only to *reject* invalid phase
    /// claims. It never supplies a replacement augmentation to the MV search.
    /// Enumerating simple alternating paths is exponential in the worst case;
    /// recursive exploration is stopped by the solver's shared state budget.
    pub(super) fn shortest_augmenting_path(
        &mut self,
        graph: &Graph,
        maximum_length: usize,
    ) -> Option<Vec<usize>> {
        if maximum_length == 0 || self.mate.iter().filter(|mate| mate.is_none()).count() < 2 {
            return None;
        }
        let upper = maximum_length.min(graph.n.saturating_sub(1));
        let mut seen = vec![false; graph.n];
        for length in (1..=upper).step_by(2) {
            if self.search_budget.is_exhausted() {
                return None;
            }
            for root in 0..graph.n {
                if self.search_budget.is_exhausted() {
                    return None;
                }
                if self.mate[root].is_some() {
                    continue;
                }
                seen.fill(false);
                seen[root] = true;
                let mut path = vec![root];
                if self.find_exact_augmenting_path(graph, root, length, false, &mut seen, &mut path)
                {
                    return Some(path);
                }
            }
        }
        None
    }

    /// `expect_matched` describes the next edge, not the parity of `current`.
    /// The visited set enforces the simple-path requirement that parity-state
    /// BFS alone cannot enforce in a general (non-bipartite) graph.
    pub(super) fn find_exact_augmenting_path(
        &mut self,
        graph: &Graph,
        current: usize,
        remaining: usize,
        expect_matched: bool,
        seen: &mut [bool],
        path: &mut Vec<usize>,
    ) -> bool {
        if !self.search_budget.consume() {
            return false;
        }
        if remaining == 0 {
            return self.mate[current].is_none();
        }
        for &edge_index in graph.adj_edges(current) {
            if self.search_budget.is_exhausted() {
                return false;
            }
            let edge = &graph.edges[edge_index];
            let next = if edge.u == current { edge.v } else { edge.u };
            if seen[next] || (self.mate[current] == Some(next)) != expect_matched {
                continue;
            }
            seen[next] = true;
            path.push(next);
            if self.find_exact_augmenting_path(
                graph,
                next,
                remaining - 1,
                !expect_matched,
                seen,
                path,
            ) {
                return true;
            }
            path.pop();
            seen[next] = false;
        }
        false
    }

    /// Reconstructs the complete unrolled alternating path connecting two exposed roots
    /// across the augmenting bridge edge.
    ///
    /// ## Parity Alignment
    /// An *unmatched* bridge joins two even alternating states, so backward
    /// traversal on either side begins with a matched edge. A *matched*
    /// bridge joins two odd states, so backward traversal begins with an
    /// unmatched edge. Either way, the two halves must lead to distinct free
    /// roots, and the spliced path is subsequently checked edge by edge.
    pub(super) fn reconstruct_augmenting_path(
        &mut self,
        graph: &Graph,
        bridge_index: usize,
    ) -> Option<Vec<usize>> {
        let edge = &graph.edges[bridge_index];
        let (u, v) = (edge.u, edge.v);

        let mut visited_u = vec![false; graph.n];
        visited_u[u] = true;
        visited_u[v] = true;

        // An unmatched bridge joins two EVEN paths; a matched bridge joins two
        // ODD paths. Backward reconstruction must begin with the corresponding
        // edge parity or it will reuse the bridge as an ordinary matched step.
        let bridge_is_matched = self.mate[u] == Some(v);
        let path_u = self.find_path_to_root(graph, u, !bridge_is_matched, &mut visited_u)?;

        // Ensure path_v is vertex-disjoint from path_u
        let mut visited_v = vec![false; graph.n];
        for &w in &path_u {
            visited_v[w] = true;
        }
        visited_v[v] = true;

        let path_v = self.find_path_to_root(graph, v, !bridge_is_matched, &mut visited_v)?;

        let root_u = path_u.first()?;
        let root_v = path_v.first()?;
        if root_u == root_v || self.mate[*root_u].is_some() || self.mate[*root_v].is_some() {
            return None;
        }

        // Full path: root_u -> ... -> u -> v -> ... -> root_v
        let mut full_path = path_u;
        for &w in path_v.iter().rev() {
            full_path.push(w);
        }

        Some(full_path)
    }

    /// Accept an augmentation only if it has a concrete certificate: a simple
    /// path of the current phase's shortest length, with exposed endpoints,
    /// the requested bridge, and correctly alternating matched status.
    ///
    /// The existing prop/petal reconstruction is tried first. If it chooses
    /// two paths that meet at a base even though another predecessor choice
    /// would reach distinct roots, the second search enumerates those choices.
    /// That second search is a correctness-first measure, not a claim of MV's
    /// O(E) phase bound; replacing it with certified linear-time DDFS remains
    /// separate algorithmic work.
    pub(super) fn certified_augmenting_path(
        &mut self,
        graph: &Graph,
        bridge_index: usize,
        tenacity: usize,
        forbidden: &[bool],
    ) -> Option<Vec<usize>> {
        if let Some(path) = self.reconstruct_augmenting_path(graph, bridge_index)
            && self.valid_augmenting_path(graph, bridge_index, tenacity, forbidden, &path)
        {
            return Some(path);
        }
        self.enumerate_certified_augmenting_path(graph, bridge_index, tenacity, forbidden)
    }

    /// Exhaustive half-path enumeration for an augmenting certificate through
    /// the bridge when the predecessor reconstruction did not produce one.
    pub(super) fn enumerate_certified_augmenting_path(
        &mut self,
        graph: &Graph,
        bridge_index: usize,
        tenacity: usize,
        forbidden: &[bool],
    ) -> Option<Vec<usize>> {
        let bridge = graph.edges.get(bridge_index)?;
        let (u, v) = (bridge.u, bridge.v);
        let bridge_matched = self.mate[u] == Some(v);
        let (u_length, v_length) = if bridge_matched {
            (self.odd_level[u]?, self.odd_level[v]?)
        } else {
            (self.even_level[u]?, self.even_level[v]?)
        };
        if u_length.checked_add(v_length)?.checked_add(1)? != tenacity
            || tenacity >= graph.n
            || forbidden.get(u).copied().unwrap_or(true)
            || forbidden.get(v).copied().unwrap_or(true)
        {
            return None;
        }

        let Self {
            mate,
            mate_edge,
            search_budget,
            ..
        } = self;
        let mut enumerator = AugmentingPathEnumerator {
            graph,
            mate,
            mate_edge,
            budget: search_budget,
            bridge_index,
            tenacity,
            forbidden,
            bridge_matched,
            v,
            v_length,
            answer: None,
        };
        let mut seen_u = vec![false; graph.n];
        for (slot, &blocked) in seen_u.iter_mut().zip(forbidden) {
            *slot = blocked;
        }
        seen_u[u] = true;
        seen_u[v] = true;
        let mut backward_u = vec![u];
        enumerator.search_u(u, u_length, !bridge_matched, &mut seen_u, &mut backward_u);
        enumerator.answer
    }

    pub(super) fn valid_augmenting_path(
        &self,
        graph: &Graph,
        bridge_index: usize,
        tenacity: usize,
        forbidden: &[bool],
        path: &[usize],
    ) -> bool {
        valid_augmenting_path_impl(
            graph,
            &self.mate,
            &self.mate_edge,
            bridge_index,
            tenacity,
            forbidden,
            path,
        )
    }

    pub(super) fn path_halves_around_bridge(
        &self,
        path: &[usize],
        u: usize,
        v: usize,
    ) -> (Vec<usize>, Vec<usize>) {
        let split = path
            .windows(2)
            .position(|pair| (pair[0] == u && pair[1] == v) || (pair[0] == v && pair[1] == u))
            .expect("certified augmenting path contains its bridge");
        if path[split] == u {
            (
                path[..=split].iter().rev().copied().collect(),
                path[split + 1..].to_vec(),
            )
        } else {
            (
                path[split + 1..].to_vec(),
                path[..=split].iter().rev().copied().collect(),
            )
        }
    }

    /// Returns the alternating walk along the petal cycle from `curr` to `petal.base`.
    ///
    /// If `first_edge_matched == true`, the first edge leaving `curr` must be MATCHED.
    /// If `first_edge_matched == false`, the first edge leaving `curr` must be UNMATCHED.
    ///
    /// Because the petal is an odd alternating cycle with `base` as its unmatched vertex,
    /// exactly one direction around the cycle alternates correctly and terminates at `base`.
    pub(super) fn unroll_petal_cycle_to_base(
        &self,
        petal: &Petal,
        curr: usize,
        first_edge_matched: bool,
    ) -> Option<Vec<usize>> {
        if curr == petal.base {
            return Some(vec![curr]);
        }
        let cycle = &petal.cycle_vertices;
        let n_c = cycle.len();
        if n_c < 3 {
            return None;
        }
        let curr_idx = cycle.iter().position(|&v| v == curr)?;

        let next_idx = (curr_idx + 1) % n_c;
        let prev_idx = (curr_idx + n_c - 1) % n_c;

        let next_v = cycle[next_idx];
        let prev_v = cycle[prev_idx];

        let next_matched = self.mate[curr] == Some(next_v);
        let prev_matched = self.mate[curr] == Some(prev_v);

        // Determine step direction along the cycle (+1 for forward, -1 for backward)
        let step_forward = if first_edge_matched {
            if next_matched {
                true
            } else if prev_matched {
                false
            } else {
                return None;
            }
        } else {
            if !next_matched {
                true
            } else if !prev_matched {
                false
            } else {
                return None;
            }
        };

        let mut path = vec![curr];
        let mut idx = curr_idx;
        let mut expect_matched = first_edge_matched;

        while cycle[idx] != petal.base {
            let next_i = if step_forward {
                (idx + 1) % n_c
            } else {
                (idx + n_c - 1) % n_c
            };
            let u = cycle[idx];
            let v = cycle[next_i];
            let is_matched = self.mate[u] == Some(v);
            if is_matched != expect_matched {
                return None;
            }
            path.push(v);
            idx = next_i;
            expect_matched = !expect_matched;
        }

        Some(path)
    }

    /// Backtracking search finding an alternating walk to an exposed root along tight edges.
    pub(super) fn find_path_to_root(
        &mut self,
        graph: &Graph,
        curr: usize,
        need_even: bool,
        visited: &mut [bool],
    ) -> Option<Vec<usize>> {
        if !self.search_budget.consume() {
            return None;
        }
        if need_even {
            if self.mate[curr].is_none() {
                // Base case: exposed root
                return Some(vec![curr]);
            }
            let partner = self.mate[curr]?;
            if visited[partner] {
                return None;
            }
            visited[partner] = true;
            let mut path = self.find_path_to_root(graph, partner, false, visited)?;
            path.push(curr);
            Some(path)
        } else {
            // Need an odd step into curr (must come via an unmatched edge).
            // Option A: follow direct predecessor props
            let predecessor = self.predecessor[curr].clone();
            for edge_idx in predecessor {
                if self.search_budget.is_exhausted() {
                    return None;
                }
                let edge = &graph.edges[edge_idx];
                let p = if edge.u == curr { edge.v } else { edge.u };

                if self.mate[curr] == Some(p) {
                    continue;
                }
                if !visited[p] && self.even_level[p].is_some() {
                    let p_level = self.even_level[p].unwrap();
                    let curr_odd = self.odd_level[curr].unwrap_or(usize::MAX);
                    if p_level < curr_odd {
                        visited[p] = true;
                        if let Some(mut path) = self.find_path_to_root(graph, p, true, visited) {
                            path.push(curr);
                            return Some(path);
                        }
                        visited[p] = false;
                    }
                }
            }

            // Note: The previous implementation had a second loop here that
            // scanned ALL incident unmatched edges (not just predecessor
            // props) as a "fallback."  This was removed because:
            //
            //   1. It duplicated the predecessor-prop loop above but with a
            //      much larger branching factor (every incident edge vs.
            //      only BFS-discovered predecessor edges).
            //   2. Combined with backtracking (visited[p] = false after a
            //      failed recursion), it produced exponential time complexity
            //      on graphs with nested blossoms, causing the algorithm to
            //      hang on the nested_petal_length_nine test case.
            //   3. The predecessor props already capture every edge that the
            //      BFS identified as leading toward the root.  Any edge NOT
            //      in the predecessor list either leads to a longer path
            //      (which we don't want) or to a vertex that hasn't been
            //      reached at an even level (which wouldn't satisfy the
            //      `even_level[p].is_some()` check anyway).
            //
            // If the predecessor-based search fails, the caller falls back
            // to `enumerate_half_paths`, which performs an exhaustive (but
            // depth-bounded) search.

            // Option B: if curr is inside a petal, route around the odd cycle via the petal bridge
            let petal_ids = self.petals_by_vertex[curr].clone();
            for petal_id in petal_ids.into_iter().rev() {
                if self.search_budget.is_exhausted() {
                    return None;
                }
                let petal = self.petals[petal_id].clone();
                if let Some(cycle_walk) = self.unroll_petal_cycle_to_base(&petal, curr, false) {
                    let can_use = cycle_walk
                        .iter()
                        .skip(1)
                        .filter(|&&v| v != petal.base)
                        .all(|&v| !visited[v]);
                    if can_use {
                        for &v in cycle_walk.iter().skip(1).filter(|&&v| v != petal.base) {
                            visited[v] = true;
                        }
                        if let Some(mut base_path) =
                            self.find_path_to_root(graph, petal.base, true, visited)
                        {
                            // Append cycle walk in reverse (from neighbor of base back to curr)
                            for &v in cycle_walk.iter().rev().skip(1) {
                                base_path.push(v);
                            }
                            return Some(base_path);
                        }
                        for &v in cycle_walk.iter().skip(1).filter(|&&v| v != petal.base) {
                            visited[v] = false;
                        }
                    }
                }
            }

            None
        }
    }
}

struct AugmentingPathEnumerator<'a> {
    graph: &'a Graph,
    mate: &'a [Option<usize>],
    mate_edge: &'a [Option<usize>],
    budget: &'a mut SearchBudget,
    bridge_index: usize,
    tenacity: usize,
    forbidden: &'a [bool],
    bridge_matched: bool,
    v: usize,
    v_length: usize,
    answer: Option<Vec<usize>>,
}

impl AugmentingPathEnumerator<'_> {
    fn search_u(
        &mut self,
        current: usize,
        remaining: usize,
        expect_matched: bool,
        seen: &mut [bool],
        backward: &mut Vec<usize>,
    ) -> bool {
        if !self.budget.consume() {
            return false;
        }
        if remaining == 0 {
            if self.mate[current].is_some() {
                return false;
            }
            let half_u = backward.clone();
            return self.search_v_from_root(&half_u);
        }
        for &edge_index in self.graph.adj_edges(current) {
            if self.budget.is_exhausted() {
                return false;
            }
            let edge = &self.graph.edges[edge_index];
            let next = if edge.u == current { edge.v } else { edge.u };
            if next == current || seen[next] || (self.mate[current] == Some(next)) != expect_matched
            {
                continue;
            }
            seen[next] = true;
            backward.push(next);
            if self.search_u(next, remaining - 1, !expect_matched, seen, backward) {
                return true;
            }
            backward.pop();
            seen[next] = false;
        }
        false
    }

    fn search_v_from_root(&mut self, half_u: &[usize]) -> bool {
        let mut seen_v = vec![false; self.graph.n];
        for (slot, &blocked) in seen_v.iter_mut().zip(self.forbidden) {
            *slot = blocked;
        }
        for &vertex in half_u {
            seen_v[vertex] = true;
        }
        seen_v[self.v] = true;
        let mut backward_v = vec![self.v];
        self.search_v(
            self.v,
            self.v_length,
            !self.bridge_matched,
            &mut seen_v,
            &mut backward_v,
            half_u,
        )
    }

    fn search_v(
        &mut self,
        current: usize,
        remaining: usize,
        expect_matched: bool,
        seen: &mut [bool],
        backward: &mut Vec<usize>,
        half_u: &[usize],
    ) -> bool {
        if !self.budget.consume() {
            return false;
        }
        if remaining == 0 {
            if self.mate[current].is_some() {
                return false;
            }
            let mut path: Vec<usize> = half_u.iter().rev().copied().collect();
            path.extend_from_slice(backward);
            if valid_augmenting_path_impl(
                self.graph,
                self.mate,
                self.mate_edge,
                self.bridge_index,
                self.tenacity,
                self.forbidden,
                &path,
            ) {
                self.answer = Some(path);
                return true;
            }
            return false;
        }
        for &edge_index in self.graph.adj_edges(current) {
            if self.budget.is_exhausted() {
                return false;
            }
            let edge = &self.graph.edges[edge_index];
            let next = if edge.u == current { edge.v } else { edge.u };
            if next == current || seen[next] || (self.mate[current] == Some(next)) != expect_matched
            {
                continue;
            }
            seen[next] = true;
            backward.push(next);
            if self.search_v(next, remaining - 1, !expect_matched, seen, backward, half_u) {
                return true;
            }
            backward.pop();
            seen[next] = false;
        }
        false
    }
}

fn valid_augmenting_path_impl(
    graph: &Graph,
    mate: &[Option<usize>],
    mate_edge: &[Option<usize>],
    bridge_index: usize,
    tenacity: usize,
    forbidden: &[bool],
    path: &[usize],
) -> bool {
    if tenacity >= graph.n
        || path.len() != tenacity + 1
        || path.len() < 2
        || tenacity.is_multiple_of(2)
    {
        return false;
    }
    let mut seen = vec![false; graph.n];
    for &vertex in path {
        if vertex >= graph.n || forbidden.get(vertex).copied().unwrap_or(true) || seen[vertex] {
            return false;
        }
        seen[vertex] = true;
    }
    if mate[path[0]].is_some() || mate[*path.last().unwrap()].is_some() {
        return false;
    }
    let bridge = &graph.edges[bridge_index];
    let mut includes_bridge = false;
    for (index, pair) in path.windows(2).enumerate() {
        let (u, v) = (pair[0], pair[1]);
        let matched = mate[u] == Some(v);
        if (index % 2 == 1) != matched {
            return false;
        }
        let edge_exists = if matched {
            mate_edge[u].is_some()
        } else {
            graph.is_adjacent(u, v)
        };
        if !edge_exists {
            return false;
        }
        if (u == bridge.u && v == bridge.v) || (u == bridge.v && v == bridge.u) {
            includes_bridge = true;
        }
    }
    includes_bridge
}
