use super::*;

impl MicaliVazirani {
    // =========================================================================
    // STATE MANAGEMENT & DERIVATION HELPERS
    // =========================================================================

    pub(super) fn validate_graph(&self, graph: &Graph) -> Result<(), MicaliVaziraniError> {
        if graph.n != self.vertex_count || edge_signature(graph) != self.edge_signature {
            return Err(MicaliVaziraniError::GraphChanged);
        }
        Ok(())
    }

    pub(super) fn ensure_search_budget(&self) -> Result<(), MicaliVaziraniError> {
        if self.search_budget.is_exhausted() {
            Err(MicaliVaziraniError::SearchBudgetExceeded {
                limit: self.search_budget.limit(),
            })
        } else {
            Ok(())
        }
    }

    pub(super) fn begin_phase(&mut self) {
        self.phase = Phase::LevelSearch;
        self.even_level.fill(None);
        self.odd_level.fill(None);
        self.min_level.fill(None);
        self.max_level.fill(None);
        self.predecessor.iter_mut().for_each(Vec::clear);
        self.petal_base.reset(self.vertex_count);
        self.bridges.clear();
        self.level_search_scans = 0;
        self.ddfs_epoch = 0;
        self.ddfs_markers.fill(DdfsMarker::default());
        self.augmenting_bridges.clear();
        self.bottleneck_tenacity = None;
        self.petals.clear();
        self.petal_by_vertex.fill(None);
        self.petals_by_vertex.iter_mut().for_each(Vec::clear);
        for q in &mut self.level_queues {
            q.clear();
        }
        self.committed_in_aug.fill(false);
        self.ddfs_pred_ptr.fill(0);
    }

    pub(super) fn derive_levels_and_edge_classes(&mut self, graph: &Graph) {
        for vertex in 0..self.vertex_count {
            self.min_level[vertex] = match (self.even_level[vertex], self.odd_level[vertex]) {
                (Some(even), Some(odd)) => Some(even.min(odd)),
                (Some(level), None) | (None, Some(level)) => Some(level),
                (None, None) => None,
            };
            self.max_level[vertex] = match (self.even_level[vertex], self.odd_level[vertex]) {
                (Some(even), Some(odd)) => Some(even.max(odd)),
                _ => None,
            };
        }

        let mut is_prop = vec![false; graph.edges.len()];
        for (edge_index, edge) in graph.edges.iter().enumerate() {
            let matched = self.mate[edge.u] == Some(edge.v);
            self.classify_prop_direction(edge_index, edge.u, edge.v, matched, &mut is_prop);
            self.classify_prop_direction(edge_index, edge.v, edge.u, matched, &mut is_prop);
        }

        self.bridges.extend(
            graph
                .edges
                .iter()
                .enumerate()
                .filter(|(index, edge)| {
                    !is_prop[*index]
                        && self.min_level[edge.u].is_some()
                        && self.min_level[edge.v].is_some()
                })
                .map(|(index, _)| index),
        );
        self.bridges.sort_unstable();
        self.bridges.dedup();
    }

    pub(super) fn classify_prop_direction(
        &mut self,
        edge_index: usize,
        from: usize,
        to: usize,
        edge_is_matched: bool,
        is_prop: &mut [bool],
    ) {
        let source_level = if edge_is_matched {
            self.odd_level[from]
        } else {
            self.even_level[from]
        };
        let Some(source_level) = source_level else {
            return;
        };
        if self.min_level[to] == Some(source_level + 1) {
            if !self.predecessor[to].contains(&edge_index) {
                self.predecessor[to].push(edge_index);
            }
            is_prop[edge_index] = true;
        }
    }

    pub(super) fn build_matching_result(
        &self,
        graph: &Graph,
        start_time: Instant,
    ) -> MatchingResult {
        let mut edges = Vec::new();
        for u in 0..self.vertex_count {
            if let Some(v) = self.mate[u]
                && u < v
                && let Some(edge_idx) = self.mate_edge[u]
            {
                edges.push(edge_idx);
            }
        }

        let edge_count = edges.len();
        let total_weight = edges.iter().map(|&i| graph.edges[i].weight_or_one()).sum();

        MatchingResult {
            edges,
            total_weight,
            is_perfect: edge_count * 2 == self.vertex_count,
            metadata: MatchingMetadata {
                iterations: self.iterations,
                augmentations: self.total_augmentations,
                blossoms_created: self.total_blossoms_created,
                blossoms_expanded: 0,
                dual_updates: 0,
                runtime_ms: start_time.elapsed().as_secs_f64() * 1000.0,
            },
        }
    }
}

pub(super) fn edge_signature(graph: &Graph) -> Vec<(usize, usize)> {
    graph
        .edges
        .iter()
        .map(|edge| (edge.u.min(edge.v), edge.u.max(edge.v)))
        .collect()
}
