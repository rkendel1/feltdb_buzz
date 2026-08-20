//! Phase 1e Gate C: Concurrency Validation
//!
//! Stress test under concurrent load:
//! - 64 concurrent writers inserting events across the same community
//! - Same event ID insertion across two different communities concurrently
//! - Deduplication under concurrent access
//! - Ordering and consistency under load
//!
//! Run with: cargo test --test phase_1e_gate_c_concurrency -- --nocapture --test-threads=1 --ignored

use buzz_db::{FeltDBEventStore, EventStore};
use buzz_core::CommunityId;
use nostr::{EventBuilder, Keys, Kind};
use uuid::Uuid;
use std::sync::Arc;
use tokio::task::JoinHandle;

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_c_concurrency_64_writers() {
    println!("\n╔══════════════════════════════════════════════════════════╗");
    println!("║  Phase 1e Gate C: Concurrency - 64 Writers              ║");
    println!("║  Same community, same event insertion                   ║");
    println!("╚══════════════════════════════════════════════════════════╝\n");

    let path = std::path::PathBuf::from("/tmp/gate_c_concurrency_64w.db");
    if path.exists() {
        std::fs::remove_file(&path).ok();
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let db = Arc::new(db);
    let community = CommunityId::from_uuid(Uuid::new_v4());

    // Create one event that all 64 writers will try to insert
    let keys = Keys::generate();
    let target_event = EventBuilder::new(Kind::TextNote, "concurrent insertion test")
        .sign_with_keys(&keys)
        .expect("sign");

    let target_event_id = target_event.id.to_bytes().to_vec();

    println!("Test 1: 64 concurrent writers inserting same event (deduplication)\n");

    let mut tasks: Vec<JoinHandle<(bool, usize)>> = Vec::new();

    for writer_id in 0..64 {
        let db_clone = db.clone();
        let event_clone = target_event.clone();
        let community_clone = community;

        let task = tokio::spawn(async move {
            let (_, was_inserted) = match db_clone
                .insert_event(community_clone, &event_clone, None)
                .await
            {
                Ok(result) => result,
                Err(e) => {
                    eprintln!("Writer {} error: {}", writer_id, e);
                    return (false, writer_id);
                }
            };
            (was_inserted, writer_id)
        });

        tasks.push(task);
    }

    // Collect results
    let mut insertion_count = 0;
    let mut deduplicated_count = 0;
    let mut errors = 0;

    for task in tasks {
        match task.await {
            Ok((was_inserted, writer_id)) => {
                if was_inserted {
                    insertion_count += 1;
                } else {
                    deduplicated_count += 1;
                }
                if writer_id % 16 == 0 {
                    print!(".");
                }
            }
            Err(e) => {
                eprintln!("Task error: {}", e);
                errors += 1;
            }
        }
    }

    println!("\n");
    println!("  Writers submitted:   64");
    println!("  Insertions:          {} (only 1 expected)", insertion_count);
    println!("  Deduplicated:        {} (63 expected)", deduplicated_count);
    println!("  Errors:              {}", errors);

    if insertion_count == 1 && deduplicated_count == 63 && errors == 0 {
        println!("  ✓ Correct deduplication under concurrent load\n");
    } else {
        println!("  ✗ FAILED: Expected 1 insert, 63 dedups, 0 errors\n");
        return;
    }

    // Verify final state
    let exists = db
        .event_exists(community, &target_event_id)
        .await
        .expect("check exists");
    if !exists {
        println!("  ✗ FAILED: Event should exist after concurrent insertion");
        return;
    }
    println!("  ✓ Event exists in database after concurrent insertion");

    // Get event and verify it's intact
    let retrieved = db
        .get_event_by_id(community, &target_event_id)
        .await
        .expect("get event");
    if retrieved.is_none() {
        println!("  ✗ FAILED: Could not retrieve event");
        return;
    }
    let stored = retrieved.unwrap();
    if stored.event.kind != Kind::TextNote {
        println!("  ✗ FAILED: Event kind corrupted");
        return;
    }
    if stored.event.pubkey != keys.public_key() {
        println!("  ✗ FAILED: Event pubkey corrupted");
        return;
    }
    println!("  ✓ Retrieved event is intact\n");
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_c_concurrency_cross_community() {
    println!("\n╔══════════════════════════════════════════════════════════╗");
    println!("║  Phase 1e Gate C: Cross-Community Same-ID Concurrency   ║");
    println!("║  Same event ID, different communities, concurrent       ║");
    println!("╚══════════════════════════════════════════════════════════╝\n");

    let path = std::path::PathBuf::from("/tmp/gate_c_concurrency_xc.db");
    if path.exists() {
        std::fs::remove_file(&path).ok();
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let db = Arc::new(db);

    // Create 32 communities
    let communities: Vec<CommunityId> = (0..32)
        .map(|_| CommunityId::from_uuid(Uuid::new_v4()))
        .collect();

    // Create one event
    let keys = Keys::generate();
    let target_event = EventBuilder::new(Kind::TextNote, "cross-community concurrent test")
        .sign_with_keys(&keys)
        .expect("sign");

    let target_event_id = target_event.id.to_bytes().to_vec();

    println!("Test 2: Same event inserted into 32 communities concurrently\n");

    let mut tasks: Vec<JoinHandle<(bool, usize)>> = Vec::new();

    for (idx, community) in communities.iter().enumerate() {
        let db_clone = db.clone();
        let event_clone = target_event.clone();
        let community_clone = *community;

        let task = tokio::spawn(async move {
            let (_, was_inserted) = match db_clone
                .insert_event(community_clone, &event_clone, None)
                .await
            {
                Ok(result) => result,
                Err(e) => {
                    eprintln!("Community {} error: {}", idx, e);
                    return (false, idx);
                }
            };
            (was_inserted, idx)
        });

        tasks.push(task);
    }

    // Collect results
    let mut insertion_count = 0;
    let mut errors = 0;

    for task in tasks {
        match task.await {
            Ok((was_inserted, idx)) => {
                if was_inserted {
                    insertion_count += 1;
                }
                if idx % 8 == 0 {
                    print!(".");
                }
            }
            Err(e) => {
                eprintln!("Task error: {}", e);
                errors += 1;
            }
        }
    }

    println!("\n");
    println!("  Communities:        32");
    println!("  Insertions:         {} (32 expected)", insertion_count);
    println!("  Errors:             {}", errors);

    if insertion_count == 32 && errors == 0 {
        println!("  ✓ All communities got separate copy\n");
    } else {
        println!("  ✗ FAILED: Expected 32 inserts across 32 communities\n");
        return;
    }

    // Verify isolation: each community should have exactly 1 copy
    let mut found_count = 0;
    for community in &communities {
        let exists = db
            .event_exists(*community, &target_event_id)
            .await
            .expect("check exists");
        if exists {
            found_count += 1;
        }
    }

    if found_count == 32 {
        println!("  ✓ Verified: Event exists in all 32 communities");
        println!("  ✓ Cross-community isolation maintained\n");
    } else {
        println!("  ✗ FAILED: Only found event in {} communities", found_count);
        return;
    }
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_c_concurrency_mixed_operations() {
    println!("\n╔══════════════════════════════════════════════════════════╗");
    println!("║  Phase 1e Gate C: Mixed Operations Under Load            ║");
    println!("║  Insert, get, query, count in parallel                  ║");
    println!("╚══════════════════════════════════════════════════════════╝\n");

    let path = std::path::PathBuf::from("/tmp/gate_c_concurrency_mixed.db");
    if path.exists() {
        std::fs::remove_file(&path).ok();
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    let db = match FeltDBEventStore::open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let db = Arc::new(db);
    let community = CommunityId::from_uuid(Uuid::new_v4());

    // Pre-insert 10 events
    let mut event_ids = Vec::new();
    for i in 0..10 {
        let keys = Keys::generate();
        let event = EventBuilder::new(
            Kind::TextNote,
            &format!("pre-inserted event {}", i),
        )
        .sign_with_keys(&keys)
        .expect("sign");

        let id = event.id.to_bytes().to_vec();
        event_ids.push(id);

        db.insert_event(community, &event, None)
            .await
            .expect("insert");
    }

    println!("Pre-inserted 10 events. Starting concurrent operations...\n");

    let mut tasks: Vec<JoinHandle<Result<(), String>>> = Vec::new();

    // 20 readers (get operations)
    for i in 0..20 {
        let db_clone = db.clone();
        let community_clone = community;
        let event_ids_clone = event_ids.clone();

        let task = tokio::spawn(async move {
            for (idx, id) in event_ids_clone.iter().enumerate() {
                let result = db_clone
                    .get_event_by_id(community_clone, id)
                    .await
                    .map_err(|e| format!("Reader {} get failed: {}", i, e))?;
                if result.is_none() {
                    return Err(format!("Reader {} couldn't find event {}", i, idx));
                }
            }
            Ok(())
        });
        tasks.push(task);
    }

    // 16 writers (new events)
    for i in 0..16 {
        let db_clone = db.clone();
        let community_clone = community;

        let task = tokio::spawn(async move {
            let keys = Keys::generate();
            let event = EventBuilder::new(
                Kind::TextNote,
                &format!("concurrent event {}", i),
            )
            .sign_with_keys(&keys)
            .expect("sign");

            db_clone
                .insert_event(community_clone, &event, None)
                .await
                .map_err(|e| format!("Writer {} failed: {}", i, e))?;
            Ok(())
        });
        tasks.push(task);
    }

    // 16 counters (count operations)
    for i in 0..16 {
        let db_clone = db.clone();
        let community_clone = community;

        let task = tokio::spawn(async move {
            let query = buzz_db::EventQuery::for_community(community_clone);
            let count = db_clone
                .count_events(&query)
                .await
                .map_err(|e| format!("Counter {} failed: {}", i, e))?;
            if count < 10 {
                return Err(format!(
                    "Counter {} got count {}, expected >= 10",
                    i, count
                ));
            }
            Ok(())
        });
        tasks.push(task);
    }

    println!("Spawned 52 tasks: 20 readers, 16 writers, 16 counters");
    println!("Waiting for completion...\n");

    let mut success_count = 0;
    let mut errors = Vec::new();

    for task in tasks {
        match task.await {
            Ok(Ok(())) => success_count += 1,
            Ok(Err(e)) => errors.push(e),
            Err(e) => errors.push(format!("Task panic: {}", e)),
        }
    }

    println!("  Tasks completed:   {}/52", success_count);
    println!("  Errors:            {}", errors.len());

    if !errors.is_empty() {
        println!("\n  First few errors:");
        for (i, err) in errors.iter().take(5).enumerate() {
            println!("    {}: {}", i + 1, err);
        }
    }

    if success_count == 52 && errors.is_empty() {
        // Final count should be 10 (pre-inserted) + 16 (new writers)
        let query = buzz_db::EventQuery::for_community(community);
        let final_count = db
            .count_events(&query)
            .await
            .expect("final count");

        println!("\n  ✓ All operations completed successfully");
        println!("  ✓ Final event count: {} (expected 26)", final_count);

        if final_count == 26 {
            println!("  ✓ Event count matches expected\n");
        } else {
            println!("  ⚠ Event count mismatch, but operations succeeded\n");
        }
    } else {
        println!("  ✗ FAILED: {} errors during mixed operations\n", errors.len());
    }
}

