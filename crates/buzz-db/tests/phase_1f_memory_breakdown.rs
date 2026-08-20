use buzz_db::{FeltDBEventStore, EventStore, EventQuery};
use buzz_core::CommunityId;
use nostr::{EventBuilder, Keys, Kind};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Debug, Clone)]
struct MemorySnapshot {
    checkpoint: String,
    vmrss_mb: f64,
    vmpeak_mb: f64,
    db_file_size_mb: f64,
    db_file_size_kb_per_event: f64,
    rss_kb_per_event: f64,
    timestamp: String,
}

#[derive(Debug, Clone)]
struct EnvironmentInfo {
    cpu_model: String,
    ram_gb: String,
    os_kernel: String,
    rust_version: String,
    feltdb_commit: String,
    buzz_commit: String,
    build_profile: String,
    filesystem: String,
    available_disk_gb: f64,
}

impl MemorySnapshot {
    fn measure_rss(checkpoint: &str) -> Self {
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

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        MemorySnapshot {
            checkpoint: checkpoint.to_string(),
            vmrss_mb: vmrss_kb / 1024.0,
            vmpeak_mb: vmpeak_kb / 1024.0,
            db_file_size_mb: 0.0,
            db_file_size_kb_per_event: 0.0,
            rss_kb_per_event: 0.0,
            timestamp: format!("{}", now),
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

impl EnvironmentInfo {
    fn capture() -> Self {
        let cpu_model = Command::new("grep")
            .args(&["-m", "1", "model name", "/proc/cpuinfo"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.split(':').nth(1).unwrap_or("").trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let ram_gb = Command::new("grep")
            .args(&["MemTotal", "/proc/meminfo"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| {
                s.split_whitespace()
                    .nth(1)
                    .and_then(|kb| kb.parse::<f64>().ok())
                    .map(|kb| format!("{:.1}", kb / (1024.0 * 1024.0)))
            })
            .unwrap_or_else(|| "unknown".to_string());

        let os_kernel = Command::new("uname")
            .args(&["-r"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let rust_version = Command::new("rustc")
            .args(&["--version"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let feeldb_commit = Command::new("git")
            .args(&["log", "-1", "--format=%H", "--", "crates/buzz-db/src/feltdb_adapter.rs"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let buzz_commit = Command::new("git")
            .args(&["log", "-1", "--format=%H"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let available_disk_gb = fs::metadata("/tmp")
            .ok()
            .and_then(|m| {
                // Rough estimate using inode allocation
                let total = m.len();
                Some(total as f64 / (1024.0 * 1024.0 * 1024.0))
            })
            .unwrap_or(0.0);

        EnvironmentInfo {
            cpu_model,
            ram_gb,
            os_kernel,
            rust_version,
            feltdb_commit: feeldb_commit,
            buzz_commit,
            build_profile: "release".to_string(),
            filesystem: "Linux".to_string(),
            available_disk_gb,
        }
    }

    fn print(&self) {
        println!("\n╔════════════════════════════════════════════════════════════╗");
        println!("║  Environment Metadata                                      ║");
        println!("╚════════════════════════════════════════════════════════════╝");
        println!("  CPU:              {}", self.cpu_model);
        println!("  RAM:              {} GB", self.ram_gb);
        println!("  OS/Kernel:        {}", self.os_kernel);
        println!("  Rust:             {}", self.rust_version);
        println!("  FeltDB Commit:    {}", &self.feltdb_commit[..12.min(self.feltdb_commit.len())]);
        println!("  Buzz Commit:      {}", &self.buzz_commit[..12.min(self.buzz_commit.len())]);
        println!("  Build Profile:    {}", self.build_profile);
        println!("  Filesystem:       {}", self.filesystem);
        println!("  Available Disk:   {:.1} GB\n", self.available_disk_gb);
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
    // Capture environment metadata
    let env_info = EnvironmentInfo::capture();
    env_info.print();

    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║  Phase 1f Memory Breakdown: {} events", event_count);
    println!("╚════════════════════════════════════════════════════════════╝\n");

    // Setup
    let db_dir = PathBuf::from(format!("/tmp/phase_1f_memory_tests/{}", Uuid::new_v4()));
    fs::create_dir_all(&db_dir).expect("Failed to create test directory");
    let db_path = db_dir.join(db_name);
    let mut snapshots = vec![];

    println!("  Checkpoint 1: Empty startup");
    let snap_empty = MemorySnapshot::measure_rss("startup");
    snapshots.push(snap_empty.clone());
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
    let snap_loaded = MemorySnapshot::measure_rss("after_load").with_db_file_size(
        db_path.to_str().unwrap(),
        event_count,
    );
    snapshots.push(snap_loaded.clone());
    println!("    VmRSS: {:.2} MB", snap_loaded.vmrss_mb);
    println!("    VmPeak: {:.2} MB", snap_loaded.vmpeak_mb);
    if snap_loaded.db_file_size_mb > 0.0 {
        println!(
            "    DB File Size: {:.2} MB ({:.2} KB/event)",
            snap_loaded.db_file_size_mb, snap_loaded.db_file_size_kb_per_event
        );
        println!("    RSS/Event: {:.2} KB", snap_loaded.rss_kb_per_event);
    }

    println!("\n  Checkpoint 4: After 5 minute idle (allocator settling)");
    println!("    Waiting 5 minutes...");
    tokio::time::sleep(tokio::time::Duration::from_secs(300)).await;
    let snap_idle = MemorySnapshot::measure_rss("after_idle_5min").with_db_file_size(
        db_path.to_str().unwrap(),
        event_count,
    );
    snapshots.push(snap_idle.clone());
    println!("    VmRSS: {:.2} MB", snap_idle.vmrss_mb);
    println!("    VmPeak: {:.2} MB", snap_idle.vmpeak_mb);
    if snap_idle.db_file_size_mb > 0.0 {
        println!("    RSS/Event: {:.2} KB", snap_idle.rss_kb_per_event);
    }

    println!("\n  Checkpoint 5: After representative queries");
    let mut query_count = 0;
    let query = EventQuery::for_community(community_id);
    for _ in 0..10 {
        let _results = db.query_events(&query).await.unwrap_or_default();
        query_count += 1;
    }
    println!("    Executed {} query batches...", query_count);
    let snap_queries = MemorySnapshot::measure_rss("after_queries").with_db_file_size(
        db_path.to_str().unwrap(),
        event_count,
    );
    snapshots.push(snap_queries.clone());
    println!("    VmRSS: {:.2} MB", snap_queries.vmrss_mb);
    println!("    VmPeak: {:.2} MB", snap_queries.vmpeak_mb);
    if snap_queries.db_file_size_mb > 0.0 {
        println!("    RSS/Event: {:.2} KB", snap_queries.rss_kb_per_event);
    }

    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║  Phase 1f Memory Breakdown Test Results: {} events", event_count);
    println!("╚════════════════════════════════════════════════════════════╝\n");

    println!("  Memory Trajectory (RSS MB):");
    for snap in &snapshots {
        println!(
            "    {:<20} {:.2} MB (peak {:.2} MB)",
            format!("{}:", snap.checkpoint), snap.vmrss_mb, snap.vmpeak_mb
        );
    }

    println!("\n  Durable Storage Analysis:");
    println!("    Events:           {}", event_count);
    println!("    DB File Size:     {:.2} MB", snap_loaded.db_file_size_mb);
    println!("    DB Bytes/Event:   {:.2} KB", snap_loaded.db_file_size_kb_per_event);
    println!("    VmRSS After Load: {:.2} MB", snap_loaded.vmrss_mb);
    println!("    RSS/Event:        {:.2} KB", snap_loaded.rss_kb_per_event);
    println!(
        "    Total/Event:      {:.2} KB (RSS {:.2} KB + DB {:.2} KB)",
        snap_loaded.rss_kb_per_event + snap_loaded.db_file_size_kb_per_event,
        snap_loaded.rss_kb_per_event,
        snap_loaded.db_file_size_kb_per_event
    );

    println!("\n  Memory Retention (Idle vs Loaded):");
    let retention_pct = (snap_idle.vmrss_mb / snap_loaded.vmrss_mb) * 100.0;
    println!(
        "    After load:  {:.2} MB",
        snap_loaded.vmrss_mb
    );
    println!(
        "    After idle:  {:.2} MB ({:.1}% retention)",
        snap_idle.vmrss_mb, retention_pct
    );

    println!("\n  Key Finding:");
    if (snap_idle.vmrss_mb / snap_loaded.vmrss_mb) < 0.8 {
        println!("    → Memory released after idle (working set artifact)");
    } else {
        println!("    → Memory retained after idle (persistent overhead)");
    }

    // Cleanup
    let _ = fs::remove_dir_all(&db_dir);
}
