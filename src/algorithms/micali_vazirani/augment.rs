use super::*;

impl MicaliVazirani {
    // =========================================================================
    // STAGE 3: Augmentation Engine & Maximal Vertex-Disjoint Paths
    // =========================================================================

    /// Stage 3: The Augmentation Engine (Finding Maximal Disjoint Paths).
    ///
    /// ## Algorithmic Purpose
    /// In the Micali–Vazirani (and Hopcroft–Karp) framework, achieving the $O(\sqrt{V} E)$ bound
    /// requires that each phase finds a **maximal collection of vertex-disjoint shortest augmenting
    /// paths** of the current bottleneck tenacity $L = t_{\min}$.
    ///
    /// ## Invariant & Bound
    /// 1. **Shortest Path Monotonicity**: Augmenting along a maximal collection of vertex-disjoint
    ///    paths of length $L$ guarantees that in the subsequent phase, the length of the shortest
    ///    augmenting path strictly increases: $L' > L$.
    /// 2. **Phase Count Bound**: Because path lengths are odd integers bounded by $V$, there are
    ///    at most $O(\sqrt{V})$ distinct phases before the matching is guaranteed to be maximum.
    /// 3. **Disjointness Invariant**: Vertices included in any augmented path are marked in
    ///    `committed_in_aug`. Any subsequent candidate bridge whose unrolled path intersects
    ///    an already committed vertex is bypassed, ensuring non-overlapping augmentations.
    pub fn run_augmentation_phase(
        &mut self,
        graph: &Graph,
        bottleneck_tenacity: usize,
    ) -> Result<usize, MicaliVaziraniError> {
        self.phase = Phase::Augmentation;
        let mut augmentations = 0;

        let candidate_bridges = self.augmenting_bridges.clone();
        for bridge_idx in candidate_bridges {
            let edge = &graph.edges[bridge_idx];
            // Skip bridges whose endpoints were already claimed by an earlier disjoint path
            if self.committed_in_aug[edge.u] || self.committed_in_aug[edge.v] {
                continue;
            }

            // Attempt to unroll a complete alternating path to distinct exposed roots
            let committed = self.committed_in_aug.clone();
            if let Some(path) =
                self.certified_augmenting_path(graph, bridge_idx, bottleneck_tenacity, &committed)
            {
                // Ensure strictly vertex-disjoint paths in this phase
                if path.iter().all(|&w| !self.committed_in_aug[w]) {
                    // A path of the queue's least bridge tenacity is only a
                    // *candidate* shortest path. Verify that no shorter
                    // augmenting path exists in the current matching before
                    // modifying any mate. This is intentionally exact and
                    // expensive while the MV layering proof is unfinished.
                    if bottleneck_tenacity > 1
                        && let Some(shorter) =
                            self.shortest_augmenting_path(graph, bottleneck_tenacity - 2)
                    {
                        self.ensure_search_budget()?;
                        return Err(MicaliVaziraniError::NonShortestAugmentation {
                            proposed: bottleneck_tenacity,
                            actual: shorter.len() - 1,
                        });
                    }
                    self.ensure_search_budget()?;
                    self.apply_augmentation(graph, &path);
                    augmentations += 1;
                }
            }
            self.ensure_search_budget()?;
        }

        Ok(augmentations)
    }
    /// Augments the matching along a path, flipping matched and unmatched edges.
    fn apply_augmentation(&mut self, graph: &Graph, path: &[usize]) {
        for chunk in path.chunks_exact(2) {
            let u = chunk[0];
            let v = chunk[1];
            let edge_index = graph
                .edge_index(u, v)
                .expect("certified augmenting path edges exist in the graph");
            self.mate[u] = Some(v);
            self.mate[v] = Some(u);
            self.mate_edge[u] = Some(edge_index);
            self.mate_edge[v] = Some(edge_index);
        }
        for &w in path {
            self.committed_in_aug[w] = true;
        }
    }
}
