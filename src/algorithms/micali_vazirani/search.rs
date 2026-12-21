use super::*;

impl MicaliVazirani {
    // =========================================================================
    // STAGE 1 & 2: Interleaved Parity BFS and Bridge Processing
    // =========================================================================

    /// Interleaves alternating parity level discovery with tenacity-ordered bridge processing.
    ///
    /// At each level `i`:
    /// 1. Vertices in `level_queues[i]` explore incident edges (unmatched if even, matched if odd).
    /// 2. Bridges of tenacity $\le 2i + 1$ are processed by DDFS.
    /// 3. Petals formed dynamically assign MAX levels to cycle vertices:
    ///    $$\text{max\_level}\[w\] = \text{tenacity} - \text{min\_level}\[w\]$$
    ///    and re-enqueue them into `level_queues[max_level]` to propagate reachability through blossoms.
    pub fn run_interleaved_search_phase(
        &mut self,
        graph: &Graph,
    ) -> Result<Option<usize>, MicaliVaziraniError> {
        self.validate_graph(graph)?;
        self.phase = Phase::LevelSearch;

        // Initialize exposed roots at even level 0
        for vertex in 0..self.vertex_count {
            if self.mate[vertex].is_none() {
                self.even_level[vertex] = Some(0);
                self.min_level[vertex] = Some(0);
                self.level_queues[0].push_back(vertex);
            }
        }

        let mut tenacity_queue = TenacityQueue::new(self.vertex_count);
        let mut bridge_queued = vec![false; graph.edges.len()];
        let max_possible_level = 2 * self.vertex_count + 1;
        let mut current_level = 0;

        while current_level <= max_possible_level {
            // Stop early if bottleneck tenacity L is found and current level exceeds (L - 1) / 2
            if let Some(bottleneck) = self.bottleneck_tenacity
                && 2 * current_level + 1 > bottleneck
            {
                break;
            }

            let is_even_level = current_level.is_multiple_of(2);

            // 1. Process vertices queued at current_level
            while let Some(u) = self.level_queues[current_level].pop_front() {
                if is_even_level {
                    // EVEN state: scan unmatched incident edges
                    for &edge_idx in graph.adj_edges(u) {
                        self.level_search_scans += 1;
                        let edge = &graph.edges[edge_idx];
                        let v = if edge.u == u { edge.v } else { edge.u };

                        // Alternating step must be unmatched
                        if self.mate[u] == Some(v) {
                            continue;
                        }

                        // BRIDGE CHECK: In Micali–Vazirani parity search, an unmatched edge
                        // connecting two EVEN states is a candidate bridge with tenacity:
                        // tenacity = even_level(u) + even_level(v) + 1
                        if let Some(v_even) = self.even_level[v] {
                            let tenacity = current_level + v_even + 1;
                            if !bridge_queued[edge_idx] {
                                bridge_queued[edge_idx] = true;
                                tenacity_queue.push(edge_idx, tenacity);
                                self.bridges.push(edge_idx);
                            }
                        } else if self.odd_level[v].is_none() {
                            let next_lvl = current_level + 1;
                            self.odd_level[v] = Some(next_lvl);
                            if self.min_level[v].is_none() {
                                self.min_level[v] = Some(next_lvl);
                            }
                            self.predecessor[v].push(edge_idx);
                            if next_lvl < self.level_queues.len() {
                                self.level_queues[next_lvl].push_back(v);
                            }
                        } else if self.odd_level[v] == Some(current_level + 1) {
                            // Parallel prop edge at the same level
                            self.predecessor[v].push(edge_idx);
                        }
                    }
                } else {
                    // ODD state: follow the unique matched edge
                    if let Some(v) = self.mate[u] {
                        self.level_search_scans += 1;
                        let next_lvl = current_level + 1;
                        // If the mate already has a shorter MIN-level path,
                        // this matched edge is a bridge, not a predecessor.
                        // In particular, two odd-level-one vertices reached
                        // from distinct free roots can be joined this way.
                        if self.min_level[v].is_some_and(|level| level < next_lvl) {
                            if let Some(edge_idx) = self.mate_edge[u]
                                && let Some(tenacity) = self.bridge_tenacity(graph, edge_idx)
                                && !bridge_queued[edge_idx]
                            {
                                bridge_queued[edge_idx] = true;
                                tenacity_queue.push(edge_idx, tenacity);
                                self.bridges.push(edge_idx);
                            }
                            // FIX (Defect 4): Even if bridge_tenacity returned
                            // None (because odd_level[v] is not yet set), the
                            // matched edge from u (odd, level current_level) to
                            // v still gives v an even-length alternating walk of
                            // length next_lvl.  If v lacks an even_level, we set
                            // it now to give v dual parity (both odd and even
                            // levels).
                            //
                            // This is essential because:
                            //   1. Petal formation: v can now participate in a
                            //      blossom (petals require dual-parity vertices).
                            //   2. Bridge detection: once v later receives an
                            //      odd_level from another path, the matched edge
                            //      becomes a detectable bridge via
                            //      bridge_tenacity.
                            //
                            // Without this fix, v never gets its even_level,
                            // the matched bridge is permanently missed in this
                            // phase, and the algorithm may declare completion
                            // while an augmenting path still exists — producing
                            // an UncertifiedOptimality error.
                            //
                            // We enqueue v at the new even level so it can
                            // propagate the search (scan unmatched edges from
                            // the new even state).  next_lvl = current_level+1,
                            // which is the next level to be processed, so v
                            // will be dequeued promptly.
                            if self.even_level[v].is_none() {
                                self.even_level[v] = Some(next_lvl);
                                if next_lvl < self.level_queues.len() {
                                    self.level_queues[next_lvl].push_back(v);
                                }
                            }
                        } else if self.even_level[v].is_none() {
                            self.even_level[v] = Some(next_lvl);
                            if self.min_level[v].is_none() {
                                self.min_level[v] = Some(next_lvl);
                            }
                            if let Some(edge_idx) = self.mate_edge[u] {
                                self.predecessor[v].push(edge_idx);
                            }
                            if next_lvl < self.level_queues.len() {
                                self.level_queues[next_lvl].push_back(v);
                            }
                        } else if self.even_level[v] == Some(next_lvl)
                            && let Some(edge_idx) = self.mate_edge[u]
                        {
                            self.predecessor[v].push(edge_idx);
                        }
                    }
                }
            }

            // 2. Process bridges of tenacity <= 2 * current_level + 1
            self.phase = Phase::BridgeProcessing;
            let max_tenacity_now = 2 * current_level + 1;

            while let Some((edge_idx, tenacity)) = tenacity_queue.peek_min() {
                if tenacity > max_tenacity_now {
                    break;
                }
                tenacity_queue.pop_min();

                // Stop if bridge exceeds known bottleneck tenacity
                if let Some(bottleneck) = self.bottleneck_tenacity
                    && tenacity > bottleneck
                {
                    break;
                }

                match self.ddfs(graph, edge_idx, tenacity) {
                    DdfsResult::Petal {
                        base,
                        cycle_vertices,
                        path_u,
                        path_v,
                    } => {
                        let petal_id = self.petals.len();
                        let petal = Petal {
                            id: petal_id,
                            base,
                            bridge_index: edge_idx,
                            tenacity,
                            cycle_vertices: cycle_vertices.clone(),
                            path_u,
                            path_v,
                        };
                        self.petals.push(petal);

                        // Assign MAX levels and dynamically enqueue activated vertices
                        for &w in &cycle_vertices {
                            if let Some(min_lvl) = self.min_level[w]
                                && tenacity >= min_lvl
                            {
                                let new_max = tenacity - min_lvl;
                                let is_higher = self.max_level[w].is_none_or(|old| new_max > old);
                                if is_higher {
                                    self.max_level[w] = Some(new_max);
                                }
                                self.petal_by_vertex[w] = Some(petal_id);
                                if !self.petals_by_vertex[w].contains(&petal_id) {
                                    self.petals_by_vertex[w].push(petal_id);
                                }

                                let mut enqueued = false;
                                if new_max.is_multiple_of(2) {
                                    if self.even_level[w].is_none_or(|old| new_max < old) {
                                        self.even_level[w] = Some(new_max);
                                        enqueued = true;
                                    }
                                } else if self.odd_level[w].is_none_or(|old| new_max < old) {
                                    self.odd_level[w] = Some(new_max);
                                    enqueued = true;
                                }

                                // Dynamic propagation through blossom
                                if enqueued
                                    && new_max > current_level
                                    && new_max < self.level_queues.len()
                                {
                                    self.level_queues[new_max].push_back(w);
                                }
                            }
                        }
                    }
                    DdfsResult::AugmentingPath { bridge_edge, .. } => {
                        if self.bottleneck_tenacity.is_none() {
                            self.bottleneck_tenacity = Some(tenacity);
                        }
                        if !self.augmenting_bridges.contains(&bridge_edge) {
                            self.augmenting_bridges.push(bridge_edge);
                        }
                    }
                    DdfsResult::SearchBudgetExceeded => {
                        return Err(MicaliVaziraniError::SearchBudgetExceeded {
                            limit: self.search_budget.limit(),
                        });
                    }
                    DdfsResult::Redundant => {}
                }
            }

            current_level += 1;
        }

        self.derive_levels_and_edge_classes(graph);
        Ok(self.bottleneck_tenacity)
    }

    /// Preserved milestone execution for Criterion benchmarks and phase-1 tests.
    pub fn run_level_search_phase(&mut self, graph: &Graph) -> Result<(), MicaliVaziraniError> {
        self.validate_graph(graph)?;
        self.begin_phase();

        let mut queue = VecDeque::new();
        for vertex in 0..self.vertex_count {
            if self.mate[vertex].is_none() {
                self.even_level[vertex] = Some(0);
                queue.push_back((vertex, false));
            }
        }

        while let Some((vertex, odd)) = queue.pop_front() {
            let level = if odd {
                self.odd_level[vertex].expect("queued odd state has a level")
            } else {
                self.even_level[vertex].expect("queued even state has a level")
            };

            for &edge_index in graph.adj_edges(vertex) {
                self.level_search_scans += 1;
                let edge = &graph.edges[edge_index];
                let neighbor = if edge.u == vertex { edge.v } else { edge.u };

                let edge_is_matched = self.mate[vertex] == Some(neighbor);
                if edge_is_matched != odd {
                    continue;
                }

                let candidate = level + 1;
                let destination = if odd {
                    &mut self.even_level[neighbor]
                } else {
                    &mut self.odd_level[neighbor]
                };
                if destination.is_none() {
                    *destination = Some(candidate);
                    queue.push_back((neighbor, !odd));
                }
            }
        }

        self.derive_levels_and_edge_classes(graph);
        self.phase = Phase::BridgeProcessing;
        Ok(())
    }

    /// Preserved milestone execution for bridge processing benchmarks and tests.
    pub fn run_bridge_processing_phase(
        &mut self,
        graph: &Graph,
    ) -> Result<Option<usize>, MicaliVaziraniError> {
        self.validate_graph(graph)?;
        if self.phase == Phase::Ready {
            self.run_level_search_phase(graph)?;
        }

        let mut queue = TenacityQueue::new(graph.n);
        for &edge_idx in &self.bridges {
            if let Some(tenacity) = self.bridge_tenacity(graph, edge_idx) {
                queue.push(edge_idx, tenacity);
            }
        }

        while let Some((edge_idx, tenacity)) = queue.pop_min() {
            if let Some(min_aug_tenacity) = self.bottleneck_tenacity
                && tenacity > min_aug_tenacity
            {
                break;
            }

            match self.ddfs(graph, edge_idx, tenacity) {
                DdfsResult::Petal {
                    base,
                    cycle_vertices,
                    path_u,
                    path_v,
                } => {
                    let petal_id = self.petals.len();
                    let petal = Petal {
                        id: petal_id,
                        base,
                        bridge_index: edge_idx,
                        tenacity,
                        cycle_vertices: cycle_vertices.clone(),
                        path_u,
                        path_v,
                    };
                    self.petals.push(petal);
                    for &w in &cycle_vertices {
                        self.petal_by_vertex[w] = Some(petal_id);
                        if !self.petals_by_vertex[w].contains(&petal_id) {
                            self.petals_by_vertex[w].push(petal_id);
                        }
                    }
                    self.assign_petal_max_levels(&cycle_vertices, tenacity);
                }
                DdfsResult::AugmentingPath { bridge_edge, .. } => {
                    if self.bottleneck_tenacity.is_none() {
                        self.bottleneck_tenacity = Some(tenacity);
                    }
                    if !self.augmenting_bridges.contains(&bridge_edge) {
                        self.augmenting_bridges.push(bridge_edge);
                    }
                }
                DdfsResult::SearchBudgetExceeded => {
                    return Err(MicaliVaziraniError::SearchBudgetExceeded {
                        limit: self.search_budget.limit(),
                    });
                }
                DdfsResult::Redundant => {}
            }
        }

        self.phase = Phase::Augmentation;
        Ok(self.bottleneck_tenacity)
    }

    // =========================================================================
    // DOUBLE DEPTH-FIRST SEARCH (DDFS) & PETAL CONTRACTION
    /// Double Depth-First Search in lockstep backwards along predecessor edges.
    ///
    /// The predecessor-only core avoids rescanning edges by:
    /// - Alternating steps between Left and Right search frontiers;
    /// - Skipping already-contracted petals via `find_petal_base`;
    /// - Consuming predecessor edges destructively.
    ///
    /// This does not bound the recursive certificate searches used to validate
    /// candidate paths and petals; those are protected by a separate work budget.
    pub fn ddfs(&mut self, graph: &Graph, bridge_index: usize, tenacity: usize) -> DdfsResult {
        if self.search_budget.is_exhausted() {
            return DdfsResult::SearchBudgetExceeded;
        }
        // A caller-supplied tenacity is not itself a certificate. Reject an
        // edge whose currently known parity levels disagree with it before
        // mutating the petal partition or predecessor scan pointers.
        if self.bridge_tenacity(graph, bridge_index) != Some(tenacity) || tenacity.is_multiple_of(2)
        {
            return DdfsResult::Redundant;
        }
        let edge = &graph.edges[bridge_index];
        let mut curr_u = self.find_petal_base(edge.u);
        let mut curr_v = self.find_petal_base(edge.v);

        if curr_u == curr_v {
            return DdfsResult::Redundant;
        }

        // Fast path: try to reconstruct an actual simple alternating path of
        // the prescribed tenacity through this bridge without invoking the
        // exhaustive half-path enumeration.
        if let Some(path) = self.reconstruct_augmenting_path(graph, bridge_index)
            && self.valid_augmenting_path(
                graph,
                bridge_index,
                tenacity,
                &self.committed_in_aug,
                &path,
            )
        {
            return self.augmenting_path_result(graph, bridge_index, path);
        }
        if self.search_budget.is_exhausted() {
            return DdfsResult::SearchBudgetExceeded;
        }

        // Run the cheap lockstep predecessor traversal before falling back to
        // the expensive certificate search. The traversal only reads/advances
        // predecessor pointers; if it finds a cycle or runs out of branches,
        // the exact augmenting-path certificate is still checked first because
        // a bridge with both a petal and an augmenting path must augment.
        self.ddfs_epoch += 1;
        let epoch = self.ddfs_epoch;

        self.ddfs_markers[curr_u] = DdfsMarker {
            epoch,
            source: VisitSource::SearchLeft,
        };
        self.ddfs_markers[curr_v] = DdfsMarker {
            epoch,
            source: VisitSource::SearchRight,
        };

        let mut path_u = vec![curr_u];
        let mut path_v = vec![curr_v];
        // Record predecessor-pointer advances so a later exact certificate
        // success leaves the scan pointers as they were before this DDFS.
        self.ddfs_advances.clear();

        let mut u_active = true;
        let mut v_active = true;

        loop {
            // Step Search Left
            if u_active {
                if let Some(pred) = self.advance_ddfs_step(graph, curr_u) {
                    self.ddfs_advances.push(curr_u);
                    let base_pred = self.find_petal_base(pred);
                    path_u.push(base_pred);

                    if self.ddfs_markers[base_pred].epoch == epoch {
                        if self.ddfs_markers[base_pred].source == VisitSource::SearchRight {
                            // Cycle in circular order: base_pred down path_u to u, bridge (u, v), then up path_v to base_pred
                            let mut cycle_vertices = Vec::new();
                            for &w in path_u.iter().rev() {
                                cycle_vertices.push(w);
                            }
                            for &w in &path_v {
                                if w != base_pred {
                                    cycle_vertices.push(w);
                                }
                            }
                            let committed = self.committed_in_aug.clone();
                            if let Some(path) = self.enumerate_certified_augmenting_path(
                                graph,
                                bridge_index,
                                tenacity,
                                &committed,
                            ) {
                                self.rewind_ddfs_steps();
                                return self.augmenting_path_result(graph, bridge_index, path);
                            }
                            if self.search_budget.is_exhausted() {
                                return DdfsResult::SearchBudgetExceeded;
                            }
                            if let Some((actual_base, cycle_vertices)) = self.certified_petal_cycle(
                                graph,
                                bridge_index,
                                tenacity,
                                base_pred,
                                cycle_vertices,
                            ) {
                                self.union_petal(actual_base, &cycle_vertices);
                                return DdfsResult::Petal {
                                    base: actual_base,
                                    cycle_vertices,
                                    path_u,
                                    path_v,
                                };
                            }
                            if self.search_budget.is_exhausted() {
                                return DdfsResult::SearchBudgetExceeded;
                            }
                            return DdfsResult::Redundant;
                        }
                    } else {
                        self.ddfs_markers[base_pred] = DdfsMarker {
                            epoch,
                            source: VisitSource::SearchLeft,
                        };
                        curr_u = base_pred;
                    }
                } else {
                    u_active = false;
                }
            }

            // Step Search Right (alternating lockstep)
            if v_active {
                if let Some(pred) = self.advance_ddfs_step(graph, curr_v) {
                    self.ddfs_advances.push(curr_v);
                    let base_pred = self.find_petal_base(pred);
                    path_v.push(base_pred);

                    if self.ddfs_markers[base_pred].epoch == epoch {
                        if self.ddfs_markers[base_pred].source == VisitSource::SearchLeft {
                            // Cycle in circular order: base_pred down path_v to v, bridge (v, u), then up path_u to base_pred
                            let mut cycle_vertices = Vec::new();
                            for &w in path_v.iter().rev() {
                                cycle_vertices.push(w);
                            }
                            for &w in &path_u {
                                if w != base_pred {
                                    cycle_vertices.push(w);
                                }
                            }
                            let committed = self.committed_in_aug.clone();
                            if let Some(path) = self.enumerate_certified_augmenting_path(
                                graph,
                                bridge_index,
                                tenacity,
                                &committed,
                            ) {
                                self.rewind_ddfs_steps();
                                return self.augmenting_path_result(graph, bridge_index, path);
                            }
                            if self.search_budget.is_exhausted() {
                                return DdfsResult::SearchBudgetExceeded;
                            }
                            if let Some((actual_base, cycle_vertices)) = self.certified_petal_cycle(
                                graph,
                                bridge_index,
                                tenacity,
                                base_pred,
                                cycle_vertices,
                            ) {
                                self.union_petal(actual_base, &cycle_vertices);
                                return DdfsResult::Petal {
                                    base: actual_base,
                                    cycle_vertices,
                                    path_u,
                                    path_v,
                                };
                            }
                            if self.search_budget.is_exhausted() {
                                return DdfsResult::SearchBudgetExceeded;
                            }
                            return DdfsResult::Redundant;
                        }
                    } else {
                        self.ddfs_markers[base_pred] = DdfsMarker {
                            epoch,
                            source: VisitSource::SearchRight,
                        };
                        curr_v = base_pred;
                    }
                } else {
                    v_active = false;
                }
            }

            // Exhausting two arbitrary predecessor branches is not by itself
            // an augmenting-path certificate. Check the exact certificate
            // first, then try to lift the remaining frontier into a petal.
            if !u_active && !v_active {
                let committed = self.committed_in_aug.clone();
                if let Some(path) = self.enumerate_certified_augmenting_path(
                    graph,
                    bridge_index,
                    tenacity,
                    &committed,
                ) {
                    self.rewind_ddfs_steps();
                    return self.augmenting_path_result(graph, bridge_index, path);
                }
                if self.search_budget.is_exhausted() {
                    return DdfsResult::SearchBudgetExceeded;
                }
                if let Some((actual_base, cycle_vertices)) =
                    self.certified_petal_cycle(graph, bridge_index, tenacity, curr_u, Vec::new())
                {
                    self.union_petal(actual_base, &cycle_vertices);
                    return DdfsResult::Petal {
                        base: actual_base,
                        cycle_vertices,
                        path_u,
                        path_v,
                    };
                }
                if self.search_budget.is_exhausted() {
                    return DdfsResult::SearchBudgetExceeded;
                }
                return DdfsResult::Redundant;
            }
        }
    }

    pub(super) fn advance_ddfs_step(&mut self, graph: &Graph, vertex: usize) -> Option<usize> {
        if self.ddfs_pred_ptr[vertex] < self.predecessor[vertex].len() {
            let edge_idx = self.predecessor[vertex][self.ddfs_pred_ptr[vertex]];
            self.ddfs_pred_ptr[vertex] += 1;
            let edge = &graph.edges[edge_idx];
            let neighbor = if edge.u == vertex { edge.v } else { edge.u };
            return Some(neighbor);
        }
        None
    }

    pub(super) fn assign_petal_max_levels(&mut self, vertices: &[usize], tenacity: usize) {
        for &v in vertices {
            if let Some(min_lvl) = self.min_level[v]
                && tenacity >= min_lvl
            {
                let new_max = tenacity - min_lvl;
                if self.max_level[v].is_none_or(|old| new_max > old) {
                    self.max_level[v] = Some(new_max);
                }
            }
        }
    }

    pub fn find_petal_base(&mut self, v: usize) -> usize {
        self.petal_base.find(v)
    }

    pub fn union_petal(&mut self, base: usize, cycle_vertices: &[usize]) {
        let root_base = self.find_petal_base(base);
        for &v in cycle_vertices {
            let root_v = self.find_petal_base(v);
            self.petal_base.union_into(root_v, root_base);
        }
    }
}
