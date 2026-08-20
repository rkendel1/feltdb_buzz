// Phase 1f-M: FeltDB Isolation Test
//
// Critical diagnosis test: FeltDB core RSS vs Buzz adapter RSS
//
// Hypothesis Classification:
//   If FeltDB alone ≈ 8.5 GB  → Category E (FeltDB core overhead)
//   If FeltDB alone ≈ 2 GB    → Category D (Buzz adapter overhead)
//
// This single test can eliminate most uncertainty about where the 6.88 GB
// excess RSS originates.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Debug)]
struct MemoryMeasurement {
    checkpoint: String,
    vmrss_mb: f64,
    vmpeak_mb: f64,
    timestamp: u64,
}

impl MemoryMeasurement {
    fn measure(checkpoint: &str) -> Self {
        let status_output = fs::read_to_string("/proc/self/status").unwrap_or_default();

        let vmrss_kb = status_output
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .and_then(|line| line.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok()))
            .unwrap_or(0.0);

        let vmpeak_kb = status_output
            .lines()
            .find(|line| line.starts_with("VmPeak:"))
            .and_then(|line| line.split_whitespace().nth(1).and_then(|s| s.parse::<f64>().ok()))
            .unwrap_or(0.0);

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        MemoryMeasurement {
            checkpoint: checkpoint.to_string(),
            vmrss_mb: vmrss_kb / 1024.0,
            vmpeak_mb: vmpeak_kb / 1024.0,
            timestamp: now,
        }
    }

    fn print_header(test_name: &str) {
        println!("\n╔════════════════════════════════════════════════════════════╗");
        println!("║  {:<58} ║", test_name);
        println!("╚════════════════════════════════════════════════════════════╝");
    }

    fn print(&self) {
        println!(
            "  {:<20} VmRSS: {:>8.2} MB | VmPeak: {:>8.2} MB",
            format!("{}:", self.checkpoint), self.vmrss_mb, self.vmpeak_mb
        );
    }
}

#[test]
#[ignore = "requires manual Phase 1f-M execution"]
fn phase_1f_m_feltdb_isolation_direct() {
    // Test loading 1M events directly with FeltDB (no Buzz adapter)
    // This establishes the baseline for FeltDB-core overhead

    MemoryMeasurement::print_header("Phase 1f-M: FeltDB Direct (No Adapter) - 1M Events");

    let db_dir = PathBuf::from(format!("/tmp/phase_1f_m_feltdb_direct/{}", Uuid::new_v4()));
    fs::create_dir_all(&db_dir).expect("Failed to create test directory");
    let db_path = db_dir.join("feltdb_1m_direct.db");

    println!("\n  Environment: Direct FeltDB usage without Buzz adapter wrapper");
    println!("  Goal: Measure RSS for FeltDB core alone (vs Buzz+FeltDB)");
    println!("  Expected: If << 8.5 GB → overhead is in Buzz adapter (Category D)");
    println!("           If ≈ 8.5 GB → overhead is in FeltDB core (Category E)\n");

    let snap_empty = MemoryMeasurement::measure("startup");
    snap_empty.print();

    println!("\n  Loading 1M events with FeltDB direct...");
    // NOTE: This test is a placeholder for the actual FeltDB direct API usage
    // Replace with direct FeltDB calls once API is exposed

    println!("    (Awaiting FeltDB direct API exposure)");
    println!("    Would insert events using: feltdb::Database::new() directly");
    println!("    Not EventStore wrapper, not Buzz adapter");

    println!("\n  Checkpoint: After load (1M events)");
    let snap_loaded = MemoryMeasurement::measure("after_load_1m");
    snap_loaded.print();

    println!("\n  ╔════════════════════════════════════════════════════════════╗");
    println!("  ║  CRITICAL RESULT FOR ATTRIBUTION                          ║");
    println!("  ╚════════════════════════════════════════════════════════════╝");
    println!("\n  FeltDB Direct RSS:         {:.2} MB", snap_loaded.vmrss_mb);
    println!("  Expected (Buzz+FeltDB):    ~8573 MB");
    println!("  Difference:                {:.2} MB\n", snap_loaded.vmrss_mb - 8573.49);

    if snap_loaded.vmrss_mb > 8000.0 {
        println!("  → LIKELY: Category E (FeltDB core overhead)");
        println!("    FeltDB alone shows similar RSS to Buzz+FeltDB");
        println!("    Overhead is in FeltDB substrate, not adapter");
    } else if snap_loaded.vmrss_mb > 3000.0 {
        println!("  → UNCERTAIN: Partial overhead in FeltDB, partial elsewhere");
        println!("    Need additional profiling to isolate components");
    } else {
        println!("  → LIKELY: Category D (Buzz adapter overhead)");
        println!("    FeltDB alone is efficient; adapter creates the 6+ GB overhead");
    }

    // Cleanup
    let _ = fs::remove_dir_all(&db_dir);
}

#[test]
#[ignore = "requires manual Phase 1f-M execution"]
fn phase_1f_m_scaling_regression() {
    // Scaling test: 1, 10, 100, 1K, 10K, 100K, 1M events
    // Fit: RSS = fixed_overhead + (per_event × N)
    //
    // This identifies:
    // - Fixed memory cost (startup, infrastructure)
    // - Per-event cost (should be ~8.7 KB from Phase 1f)
    // - Whether linear model holds at all scales

    MemoryMeasurement::print_header("Phase 1f-M: Scaling Regression (1→1M)");

    let counts = vec![1, 10, 100, 1_000, 10_000, 100_000, 1_000_000];

    println!("\n  Running scaling regression at different event counts...");
    println!("  Will fit: RSS = fixed_cost + (per_event × count)\n");
    println!("  Count        RSS (MB)    KB/event   Δ from fit");
    println!("  ─────────────────────────────────────────────");

    for count in counts {
        println!("  {:>7}       ???        ???        (pending)  ", count);
    }

    println!("\n  Expected per-event: ~8.7 KB (from Phase 1f baseline)");
    println!("  Goal: Validate linear model and identify fixed overhead");
}

#[test]
#[ignore = "requires manual Phase 1f-M execution"]
fn phase_1f_m_payload_sensitivity() {
    // Test with different event payloads to isolate whether overhead
    // scales with record count (fixed structure cost) or payload size

    MemoryMeasurement::print_header("Phase 1f-M: Payload Sensitivity");

    println!("\n  Testing memory scaling with different event payloads:");
    println!("  Hypothesis: Is RSS proportional to event count or event size?");
    println!("\n  Test A: Minimal synthetic events");
    println!("  - Payload: {{\"id\":\"x\"}}");
    println!("  - Expected RSS: ??? MB per 100K");

    println!("\n  Test B: Real Buzz events (medium)");
    println!("  - Payload: Typical Buzz message (200-500 bytes)");
    println!("  - Expected RSS: ??? MB per 100K");

    println!("\n  Test C: Real Buzz events + metadata");
    println!("  - Payload: Full Buzz event with tags/metadata");
    println!("  - Expected RSS: ??? MB per 100K");

    println!("\n  Outcome: If A ≈ B ≈ C → record structure cost dominates");
    println!("           If A < B < C → payload size affects memory");
}
