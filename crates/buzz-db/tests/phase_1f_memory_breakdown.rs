use buzz_db::{FeltDBEventStore, EventStore};
use buzz_core::CommunityId;
use nostr::{EventBuilder, Keys, Kind};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone)]
struct MemorySnapshot {
    vmrss_mb: f64,
    vmpeak_mb: f64,
    db_file_size_mb: f64,
    db_file_size_kb_per_event: f64,
    rss_kb_per_event: f64,
}

impl MemorySnapshot {
    fn measure_rss() -> Self {
        let status_output = fs::read_to_string("/proc/self/status")
            .unwrap_or_default();

        let vmrss_kb = status_output
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .and_then(|line| {
                line.split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<f64>().ok())
            })
            .unwrap_or(0.0);

        let vmpeak_kb = status_output
            .lines()
            .find(|line| line.starts_with("VmPeak:"))
            .and_then(|line| {
                line.split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<f64>().ok())
            })
            .unwrap_or(0.0);

        MemorySnapshot {
            vmrss_mb: vmrss_kb / 1024.0,
            vmpeak_mb: vmpeak_kb / 1024.0,
            db_file_size_mb: 0.0,
            db_file_size_kb_per_event: 0.0,
            rss_kb_per_event: 0.0,
        }
    }

    fn with_db_file_size(mut self, db_path: &str, event_count: u64) -> Self {
        if let Ok(metadata) = fs::metadata(db_path) {
            let db_size_bytes = metadata.len();
            self.db_file_size_mb = db_size_bytes as f64 / (1024.0 * 1024.0);
            if event_count > 0 {
                self.db_file_size_kb_per_event = (db_size_bytes as f64 / 1024.0) / event_count as f64;
                self.rss_kb_per_event = (self.vmrss_mb * 1024.0) / event_count as f64;
            }
        }
        self
    }
}

#[tokio::test]
#[ignore = "requires manual Phase 1f execution"]
async fn phase_1f_memory_breakdown_10k() {
    run_memory_test(10_000, "phase_1f_memory_10k.db").await;
}

#[tokio::test]
#[ignore = "requires manual Phase 1f execution"]
async fn phase_1f_memory_breakdown_100k() {
    run_memory_test(100_000, "phase_1f_memory_100k.db").await;
}

#[tokio::test]
#[ignore = "requires manual Phase 1f execution"]
async fn phase_1f_memory_breakdown_1m() {
    run_memory_test(1_000_000, "phase_1f_memory_1m.db").await;
}

async fn run_memory_test(event_count: u64, db_name: &str) {
    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║  Phase 1f Memory Breakdown: {} events", event_count);
    println!("╚════════════════════════════════════════════════════════════╝\n");

    // Setup
    let db_dir = PathBuf::from(format!("/tmp/phase_1f_memory_tests/{}", Uuid::new_v4()));
    fs::create_dir_all(&db_dir).expect("Failed to create test directory");
    let db_path = db_dir.join(db_name);

    println!("  Checkpoint 1: Empty startup");
    let snap_empty = MemorySnapshot::measure_rss();
    println!("    VmRSS: {:.2} MB", snap_empty.vmrss_mb);
    println!("    VmPeak: {:.2} MB", snap_empty.vmpeak_mb);

    println!("\n  Checkpoint 2: Creating adapter and loading {} events...", event_count);
    let db = FeltDBEventStore::open(db_path.to_str().unwrap())
        .expect("Failed to open FeltDB");
    let community_id = CommunityId::from_uuid(Uuid::new_v4());
    let keys = Keys::generate();

    for i in 0..event_count {
        if i % 100_000 == 0 && i > 0 {
            println!("    Loaded {} events...", i);
        }

        let event = EventBuilder::new(Kind::Custom(9001), &format!("test event {}", i))
            .sign_with_keys(&keys)
            .expect("sign");

        let _ = db.insert_event(community_id, &event, None).await;
    }

    println!("    Load complete.");

    println!("\n  Checkpoint 3: After load (no queries)");
    let snap_loaded = MemorySnapshot::measure_rss().with_db_file_size(
        db_path.to_str().unwrap(),
        event_count,
    );
    println!("    VmRSS: {:.2} MB", snap_loaded.vmrss_mb);
    println!("    VmPeak: {:.2} MB", snap_loaded.vmpeak_mb);
    if snap_loaded.db_file_size_mb > 0.0 {
        println!(
            "    DB File Size: {:.2} MB ({:.2} KB/event)",
            snap_loaded.db_file_size_mb, snap_loaded.db_file_size_kb_per_event
        );
        println!("    RSS/Event: {:.2} KB", snap_loaded.rss_kb_per_event);
    }

    println!("\n  Phase 1f Memory Breakdown Test Summary");
    println!("    Events: {}", event_count);
    println!("    VmRSS after load: {:.2} MB", snap_loaded.vmrss_mb);
    println!("    DB file size: {:.2} MB", snap_loaded.db_file_size_mb);
    println!(
        "    Total memory/event: {:.2} KB (RSS {:.2} KB + DB {:.2} KB)",
        snap_loaded.rss_kb_per_event + snap_loaded.db_file_size_kb_per_event,
        snap_loaded.rss_kb_per_event,
        snap_loaded.db_file_size_kb_per_event
    );

    // Cleanup
    let _ = fs::remove_dir_all(&db_dir);
}
