//! Parity testing framework for EventStore implementations.
//!
//! This module provides infrastructure for comparing results from different
//! EventStore implementations (Postgres, FeltDB, etc.) to ensure behavioral
//! parity.
//!
//! The parity test suite:
//! - Uses a controlled event corpus
//! - Runs identical queries against multiple implementations
//! - Compares results (IDs, ordering, counts, filtering)
//! - Measures performance (latency, throughput)
//! - Reports metrics for analysis

use std::time::Instant;
use chrono::{DateTime, Utc};
use nostr::{Keys, Kind, Tag};
use uuid::Uuid;

use buzz_core::CommunityId;
use crate::EventStore;

/// Benchmark metrics for a single operation.
#[derive(Debug, Clone)]
pub struct OperationMetrics {
    /// Operation name (e.g., "insert_event", "query_events").
    pub operation: String,
    /// Number of operations executed.
    pub count: u64,
    /// Total elapsed time (microseconds).
    pub elapsed_micros: u64,
    /// Per-operation average (microseconds).
    pub avg_micros: f64,
    /// Minimum operation time (microseconds).
    pub min_micros: u64,
    /// Maximum operation time (microseconds).
    pub max_micros: u64,
    /// p50 latency (microseconds).
    pub p50_micros: u64,
    /// p95 latency (microseconds).
    pub p95_micros: u64,
    /// p99 latency (microseconds).
    pub p99_micros: u64,
}

impl OperationMetrics {
    /// Operations per second.
    pub fn throughput_ops_sec(&self) -> f64 {
        if self.elapsed_micros == 0 {
            return 0.0;
        }
        (self.count as f64) / (self.elapsed_micros as f64 / 1_000_000.0)
    }

    /// Microseconds per operation.
    pub fn latency_micros(&self) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        self.elapsed_micros as f64 / self.count as f64
    }
}

/// Execution context for parity tests.
pub struct PurityTestContext {
    /// Test community ID.
    pub community_id: CommunityId,
    /// Test community UUID (often same as community_id for tests).
    pub community_uuid: Uuid,
    /// Test channel ID.
    pub channel_id: Uuid,
    /// Start time of the test run.
    pub started_at: DateTime<Utc>,
}

impl PurityTestContext {
    /// Create a new test context with generated IDs.
    pub fn new() -> Self {
        let community_uuid = Uuid::new_v4();
        Self {
            community_id: CommunityId::from_uuid(community_uuid),
            community_uuid,
            channel_id: Uuid::new_v4(),
            started_at: Utc::now(),
        }
    }
}

impl Default for PurityTestContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Generate a representative event corpus for benchmarking.
pub struct EventCorpusBuilder {
    /// Number of events to generate.
    pub event_count: usize,
    /// Number of unique authors.
    pub author_count: usize,
    /// Distribution of event kinds (weighted).
    pub kind_distribution: Vec<(u16, usize)>,
}

impl EventCorpusBuilder {
    /// Create a new corpus builder with reasonable defaults.
    pub fn new() -> Self {
        // Typical Buzz event distribution:
        // - Text notes (kind 1): 60%
        // - Reactions (kind 7): 20%
        // - Deletions (kind 5): 5%
        // - Other (profiles, etc.): 15%
        Self {
            event_count: 10_000,
            author_count: 100,
            kind_distribution: vec![
                (1, 6000),   // Text notes
                (7, 2000),   // Reactions
                (5, 500),    // Deletions
                (0, 750),    // Profiles
                (3, 750),    // Follows
            ],
        }
    }

    /// Set the total event count.
    pub fn with_event_count(mut self, count: usize) -> Self {
        self.event_count = count;
        self
    }

    /// Set the number of unique authors.
    pub fn with_author_count(mut self, count: usize) -> Self {
        self.author_count = count;
        self
    }

    /// Build the event corpus (returns (event_bytes, description)).
    ///
    /// Returns a list of events serialized as their byte representation.
    /// This is suitable for benchmarking serialization/storage overhead.
    pub fn build(&self) -> Vec<String> {
        let mut corpus = Vec::new();

        // Generate events according to distribution
        for (kind_u16, count) in &self.kind_distribution {
            for i in 0..(*count) {
                let author_idx = (i % self.author_count) as u32;
                let keys = Keys::generate(); // In real test, reuse per author

                // Create a minimal event for benchmarking
                let content = format!("Test message {}", i);

                // This is a placeholder — real implementation would use
                // the nostr::Event builder. For now, just track the schema.
                corpus.push(format!(
                    "kind:{},author:{},content_len:{}",
                    kind_u16,
                    author_idx,
                    content.len()
                ));
            }
        }

        corpus
    }
}

impl Default for EventCorpusBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Summary of parity test results.
#[derive(Debug, Clone)]
pub struct ParityTestSummary {
    /// Test name.
    pub test_name: String,
    /// Number of events tested.
    pub event_count: usize,
    /// All queries produced identical results.
    pub all_results_match: bool,
    /// Postgres implementation metrics.
    pub postgres_metrics: Option<OperationMetrics>,
    /// FeltDB implementation metrics (when available).
    pub feltdb_metrics: Option<OperationMetrics>,
}

impl ParityTestSummary {
    /// Performance ratio (FeltDB / Postgres).
    /// > 1.0 means FeltDB is slower.
    /// < 1.0 means FeltDB is faster.
    pub fn performance_ratio(&self) -> Option<f64> {
        match (self.feltdb_metrics.as_ref(), self.postgres_metrics.as_ref()) {
            (Some(feltdb), Some(postgres)) => {
                if postgres.latency_micros() > 0.0 {
                    Some(feltdb.latency_micros() / postgres.latency_micros())
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_purity_context_generation() {
        let ctx = PurityTestContext::new();
        assert_eq!(ctx.community_id, CommunityId::from_uuid(ctx.community_uuid));
    }

    #[test]
    fn test_event_corpus_builder() {
        let corpus = EventCorpusBuilder::new()
            .with_event_count(1000)
            .with_author_count(50)
            .build();
        assert_eq!(corpus.len(), 1000);
    }
}
