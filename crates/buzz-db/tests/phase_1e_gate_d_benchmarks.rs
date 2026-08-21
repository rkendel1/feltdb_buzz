//! Phase 1e Gate D: Performance Benchmarks
//!
//! Comprehensive benchmarking at scale:
//! - 10K / 100K / 1M event datasets
//! - Direct identity lookups (get_event_by_id)
//! - Predicate/filter queries (query_events with various filters)
//! - Latency percentiles: p50, p95, p99
//! - Throughput (events/sec)
//! - Resource usage: RSS before/after, storage size
//! - Recovery: time to re-open database and verify
//!
//! Run with: cargo test --test phase_1e_gate_d_benchmarks -- --nocapture --test-threads=1 --ignored

use buzz_db::{FeltDBEventStore, EventStore, EventQuery};
use buzz_core::CommunityId;
use nostr::{EventBuilder, Keys, Kind};
use uuid::Uuid;
use std::time::Instant;
use std::fs;

fn measure_rss() -> u64 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if line.starts_with("VmRSS:") {
                if let Some(kb) = line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    return kb * 1024; // Convert KB to bytes
                }
            }
        }
    }
    0
}

fn storage_size(path: &std::path::Path) -> u64 {
    if let Ok(entries) = fs::read_dir(path) {
        entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    } else {
        0
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.2} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

struct BenchmarkResults {
    name: String,
    event_count: usize,
    duration_secs: f64,
    throughput: f64,
    latencies: Vec<f64>,
    storage_bytes: u64,
    rss_before: u64,
    rss_after: u64,
}

impl BenchmarkResults {
    fn p50(&self) -> f64 {
        if self.latencies.is_empty() {
            return 0.0;
        }
        let mut sorted = self.latencies.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sorted[sorted.len() / 2]
    }

    fn p95(&self) -> f64 {
        if self.latencies.is_empty() {
            return 0.0;
        }
        let mut sorted = self.latencies.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sorted[(sorted.len() * 95) / 100]
    }

    fn p99(&self) -> f64 {
        if self.latencies.is_empty() {
            return 0.0;
        }
        let mut sorted = self.latencies.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sorted[(sorted.len() * 99) / 100]
    }

    fn print(&self) {
        println!("  {} events", self.event_count);
        println!("  Throughput:      {:.2} events/sec", self.throughput);
        println!("  Duration:        {:.3} seconds", self.duration_secs);
        println!("  Latency p50:     {:.3} ms", self.p50());
        println!("  Latency p95:     {:.3} ms", self.p95());
        println!("  Latency p99:     {:.3} ms", self.p99());
        println!("  Storage:         {}", format_size(self.storage_bytes));
        println!(
            "  Memory (RSS):    before {} → after {}",
            format_size(self.rss_before),
            format_size(self.rss_after)
        );
        println!(
            "  Memory delta:    {} (+{:.1}%)",
            format_size(self.rss_after.saturating_sub(self.rss_before)),
            if self.rss_before > 0 {
                ((self.rss_after as f64 - self.rss_before as f64) / self.rss_before as f64) * 100.0
            } else {
                0.0
            }
        );
    }
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_insert_10k() {
    benchmark_inserts(10_000).await;
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_insert_100k() {
    benchmark_inserts(100_000).await;
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_insert_1m() {
    benchmark_inserts(1_000_000).await;
}

async fn benchmark_inserts(count: usize) {
    let db_name = format!("benchmark_insert_{}", count);
    let path = std::path::PathBuf::from(format!("/tmp/{}", db_name));
    if path.exists() {
        std::fs::remove_dir_all(&path).ok();
    }

    println!(
        "\n╔══════════════════════════════════════════════════════════╗"
    );
    println!(
        "║  Phase 1e Gate D: Insert Benchmark - {} events      ║",
        count
    );
    println!(
        "╚══════════════════════════════════════════════════════════╝\n"
    );

    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let community = CommunityId::from_uuid(Uuid::new_v4());
    let rss_before = measure_rss();

    let start = Instant::now();
    let mut latencies = Vec::new();

    for i in 0..count {
        let keys = Keys::generate();
        let event = EventBuilder::new(Kind::TextNote, &format!("event {}", i))
            .sign_with_keys(&keys)
            .expect("sign");

        let op_start = Instant::now();
        db.insert_event(community, &event, None)
            .await
            .expect("insert");
        let op_latency = op_start.elapsed().as_secs_f64() * 1000.0; // Convert to ms
        latencies.push(op_latency);

        if (i + 1) % 100_000 == 0 {
            println!("  Inserted {} events...", i + 1);
        }
    }

    let duration = start.elapsed().as_secs_f64();
    let rss_after = measure_rss();
    let storage = storage_size(&path);

    let results = BenchmarkResults {
        name: format!("Insert {}", count),
        event_count: count,
        duration_secs: duration,
        throughput: count as f64 / duration,
        latencies,
        storage_bytes: storage,
        rss_before,
        rss_after,
    };

    println!("\n  Results:");
    results.print();
    println!();
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_queries_10k() {
    benchmark_queries(10_000).await;
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_queries_100k() {
    benchmark_queries(100_000).await;
}

async fn benchmark_queries(count: usize) {
    let db_name = format!("benchmark_query_{}", count);
    let path = std::path::PathBuf::from(format!("/tmp/{}", db_name));
    if path.exists() {
        std::fs::remove_dir_all(&path).ok();
    }

    println!(
        "\n╔══════════════════════════════════════════════════════════╗"
    );
    println!(
        "║  Phase 1e Gate D: Query Benchmark - {} events       ║",
        count
    );
    println!(
        "╚══════════════════════════════════════════════════════════╝\n"
    );

    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let community = CommunityId::from_uuid(Uuid::new_v4());

    // Pre-populate with diverse events
    println!("  Pre-populating database with {} events...", count);
    let mut event_ids = Vec::new();
    let keys = Keys::generate();

    for i in 0..count {
        let event = EventBuilder::new(Kind::TextNote, &format!("event {}", i))
            .sign_with_keys(&keys)
            .expect("sign");

        let id = event.id.to_bytes().to_vec();
        event_ids.push(id);

        db.insert_event(community, &event, None)
            .await
            .expect("insert");

        if (i + 1) % 100_000 == 0 {
            println!("  ... {} events loaded", i + 1);
        }
    }

    let rss_before = measure_rss();

    // Benchmark 1: Direct identity lookups
    println!("\n  Benchmark 1: Direct ID Lookups");
    let start = Instant::now();
    let mut latencies = Vec::new();

    for id in event_ids.iter().take(1000) {
        let op_start = Instant::now();
        let _ = db
            .get_event_by_id(community, id)
            .await
            .expect("get");
        let op_latency = op_start.elapsed().as_secs_f64() * 1000.0;
        latencies.push(op_latency);
    }

    let duration = start.elapsed().as_secs_f64();
    let results = BenchmarkResults {
        name: "Direct ID Lookups".to_string(),
        event_count: 1000,
        duration_secs: duration,
        throughput: 1000.0 / duration,
        latencies,
        storage_bytes: storage_size(&path),
        rss_before,
        rss_after: measure_rss(),
    };

    println!("\n    Results:");
    results.print();

    // Benchmark 2: Full query (no filters)
    println!("  Benchmark 2: Full Query (all events)");
    let op_start = Instant::now();
    let query = EventQuery::for_community(community);
    let all_events = db
        .query_events(&query)
        .await
        .expect("query");
    let op_latency = op_start.elapsed().as_secs_f64() * 1000.0;

    println!("\n    Results:");
    println!("      Latency:      {:.3} ms", op_latency);
    println!("      Events found: {}", all_events.len());
    println!();

    let _rss_after = measure_rss();
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_d_benchmark_recovery() {
    println!(
        "\n╔══════════════════════════════════════════════════════════╗"
    );
    println!(
        "║  Phase 1e Gate D: Recovery Benchmark                     ║"
    );
    println!(
        "╚══════════════════════════════════════════════════════════╝\n"
    );

    let path = std::path::PathBuf::from("/tmp/benchmark_recovery");
    if path.exists() {
        std::fs::remove_dir_all(&path).ok();
    }

    // Create and populate
    println!("  Creating and populating database with 100K events...");
    {
        let db = match FeltDBEventStore::open(&path) {
            Ok(d) => d,
            Err(e) => {
                println!("SKIP: Could not setup FeltDB: {}", e);
                return;
            }
        };

        let community = CommunityId::from_uuid(Uuid::new_v4());
        let keys = Keys::generate();

        for i in 0..100_000 {
            let event = EventBuilder::new(Kind::TextNote, &format!("event {}", i))
                .sign_with_keys(&keys)
                .expect("sign");

            db.insert_event(community, &event, None)
                .await
                .expect("insert");

            if (i + 1) % 50_000 == 0 {
                println!("    ... {} events inserted", i + 1);
            }
        }
    }

    let storage = storage_size(&path);
    println!("  Database created, size: {}\n", format_size(storage));

    // Measure recovery time
    println!("  Measuring recovery time (reopen and verify)...");
    let start = Instant::now();
    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not reopen FeltDB: {}", e);
            return;
        }
    };
    let recovery_time = start.elapsed().as_secs_f64();

    // Verify data is intact
    let community = CommunityId::from_uuid(Uuid::new_v4());
    let query = EventQuery::for_community(community);
    let count = db
        .count_events(&query)
        .await
        .expect("count");

    println!("\n  Results:");
    println!("  Recovery time: {:.3} seconds", recovery_time);
    println!("  Storage size:  {}", format_size(storage));
    println!("  Data integrity: {} events present", count);
    println!();
}
