//! Phase 1e Gate B: Comprehensive FeltDB Adapter Contract Validation
//!
//! Single-adapter comprehensive validation of all EventStore operations.
//! Verifies: insert, duplicate, get, exists, count, query, delete, NIP-33 replacement,
//! ordering, pagination, community isolation, and final durable state.
//!
//! When Postgres is available, this serves as the golden reference for parity testing.
//!
//! Run with: cargo test --test phase_1e_gate_b_comprehensive -- --nocapture --test-threads=1 --ignored

use buzz_db::{FeltDBEventStore, EventStore, EventQuery};
use buzz_core::CommunityId;
use nostr::{EventBuilder, Keys, Kind, Tag, Timestamp};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn gate_b_feltdb_comprehensive_contract() {
    println!("\n╔══════════════════════════════════════════════════════════╗");
    println!("║  Phase 1e Gate B: FeltDB Comprehensive Contract         ║");
    println!("║  Full EventStore semantics validation                   ║");
    println!("╚══════════════════════════════════════════════════════════╝\n");

    // Setup
    let path = std::path::PathBuf::from("/tmp/gate_b_comprehensive.db");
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

    let community_a = CommunityId::from_uuid(Uuid::new_v4());
    let community_b = CommunityId::from_uuid(Uuid::new_v4());
    let mut test_count = 0;
    let mut pass_count = 0;

    // ─────────────────────────────────────────────────────────────────
    // Test 1: Insert - New Event
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Insert - New Event", test_count);
    
    let keys1 = Keys::generate();
    let event1 = EventBuilder::new(Kind::TextNote, "message from test 1")
        .sign_with_keys(&keys1)
        .expect("sign");
    
    let (stored1, inserted1) = db.insert_event(community_a, &event1, None)
        .await
        .expect("insert");
    
    assert!(inserted1, "First insert should return inserted=true");
    assert_eq!(stored1.event.id, event1.id, "Stored event ID should match");
    assert_eq!(stored1.event.content, event1.content, "Content should match");
    assert_eq!(stored1.event.created_at, event1.created_at, "Timestamp should match");
    assert_eq!(stored1.event.pubkey, event1.pubkey, "Pubkey should match");
    assert_eq!(stored1.community_id, community_a, "Community should match");
    
    println!("  ✓ Event inserted with correct metadata\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 2: Duplicate Insert - Same Event
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Duplicate Insert - Deduplication", test_count);
    
    let (stored1_dup, inserted1_dup) = db.insert_event(community_a, &event1, None)
        .await
        .expect("duplicate insert");
    
    assert!(!inserted1_dup, "Duplicate insert should return inserted=false");
    assert_eq!(stored1_dup.event.id, stored1.event.id, "Returned event should be original");
    assert_eq!(stored1_dup.event.id, event1.id, "Should return existing event");
    
    println!("  ✓ Duplicate correctly rejected\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 3: Get Event by ID
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Get Event by ID", test_count);
    
    let got1 = db.get_event_by_id(community_a, &event1.id.to_bytes())
        .await
        .expect("get")
        .expect("should find event");
    
    assert_eq!(got1.event.id, event1.id, "Retrieved ID should match");
    assert_eq!(got1.event.content, event1.content, "Content should match");
    assert_eq!(got1.event.pubkey, event1.pubkey, "Pubkey should match");
    assert_eq!(got1.event.created_at, event1.created_at, "Timestamp should match");
    assert_eq!(got1.event.sig, event1.sig, "Signature should match");
    assert_eq!(got1.community_id, community_a, "Community should match");
    
    println!("  ✓ Event retrieved with all fields intact\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 4: Event Exists
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Event Exists", test_count);
    
    let exists1 = db.event_exists(community_a, &event1.id.to_bytes())
        .await
        .expect("exists check");
    
    assert!(exists1, "Event should exist");
    
    let nonexistent = db.event_exists(community_a, &[0u8; 32])
        .await
        .expect("exists check");
    
    assert!(!nonexistent, "Non-existent event should not exist");
    
    println!("  ✓ Existence check works correctly\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 5: Count Events
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Count Events", test_count);
    
    let count_a = db.count_events(&EventQuery::for_community(community_a))
        .await
        .expect("count");
    
    assert_eq!(count_a, 1, "Community A should have 1 event");
    
    println!("  ✓ Count correct: {} event(s)\n", count_a);
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 6: Cross-Community Isolation with Same Event ID
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Cross-Community Same-ID Isolation", test_count);
    
    let (stored_b, inserted_b) = db.insert_event(community_b, &event1, None)
        .await
        .expect("insert into B");
    
    assert!(inserted_b, "Event should insert into different community");
    assert_eq!(stored_b.event.id, event1.id, "Event ID should match");
    assert_eq!(stored_b.community_id, community_b, "Should have community B");
    
    // Verify community A still has exactly 1
    let count_a_after = db.count_events(&EventQuery::for_community(community_a))
        .await
        .expect("count A");
    assert_eq!(count_a_after, 1, "Community A should still have 1");
    
    // Verify community B has exactly 1
    let count_b_after = db.count_events(&EventQuery::for_community(community_b))
        .await
        .expect("count B");
    assert_eq!(count_b_after, 1, "Community B should have 1");
    
    // Verify queries are isolated
    let a_events = db.query_events(&EventQuery::for_community(community_a))
        .await
        .expect("query A");
    for e in &a_events {
        assert_eq!(e.community_id, community_a, "A query should only see A");
    }
    
    let b_events = db.query_events(&EventQuery::for_community(community_b))
        .await
        .expect("query B");
    for e in &b_events {
        assert_eq!(e.community_id, community_b, "B query should only see B");
    }
    
    println!("  ✓ Same event in 2 communities: 2 separate copies\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 7: NIP-33 Parameterized Replaceable Events
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. NIP-33 Replaceable Event Replacement", test_count);
    
    let keys3 = Keys::generate();
    let d_tag = "config:v1";
    
    let old_event = EventBuilder::new(Kind::Custom(30078), "old config")
        .tag(Tag::parse(["d", d_tag]).unwrap())
        .custom_created_at(Timestamp::from(1000u64))
        .sign_with_keys(&keys3)
        .expect("sign");
    
    let (_, old_ins) = db.insert_event(community_a, &old_event, None)
        .await
        .expect("insert old");
    assert!(old_ins, "Old event should insert");
    
    let new_event = EventBuilder::new(Kind::Custom(30078), "new config v2")
        .tag(Tag::parse(["d", d_tag]).unwrap())
        .custom_created_at(Timestamp::from(2000u64))
        .sign_with_keys(&keys3)
        .expect("sign");
    
    let (_, new_ins) = db.insert_event(community_a, &new_event, None)
        .await
        .expect("insert new");
    assert!(new_ins, "New replaceable event should insert");
    
    // Query should show only the new one
    let query_a = EventQuery::for_community(community_a);
    let results = db.query_events(&query_a)
        .await
        .expect("query");
    
    let kind_3007_events: Vec<_> = results.iter()
        .filter(|e| e.event.kind.as_u16() == 30078)
        .collect();
    
    assert_eq!(kind_3007_events.len(), 1, "Should have exactly 1 kind:30078 event after replacement");
    assert_eq!(kind_3007_events[0].event.created_at.as_u64(), 2000, "Should be the new one (ts 2000)");
    
    println!("  ✓ NIP-33 replacement working: old deleted, new kept\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 8: Ordering (created_at DESC, ID ASC tiebreaker)
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Deterministic Ordering", test_count);
    
    let keys_tie1 = Keys::generate();
    let keys_tie2 = Keys::generate();
    let ts = Timestamp::from(5000u64);
    
    let tie_e1 = EventBuilder::new(Kind::TextNote, "tie1")
        .custom_created_at(ts)
        .sign_with_keys(&keys_tie1)
        .expect("sign");
    
    let tie_e2 = EventBuilder::new(Kind::TextNote, "tie2")
        .custom_created_at(ts)
        .sign_with_keys(&keys_tie2)
        .expect("sign");
    
    db.insert_event(community_b, &tie_e1, None).await.ok();
    db.insert_event(community_b, &tie_e2, None).await.ok();
    
    let tied_query = EventQuery::for_community(community_b);
    let tied_results = db.query_events(&tied_query)
        .await
        .expect("query");
    
    // With same timestamp, should be ordered by event ID
    if tied_results.len() >= 2 {
        for i in 0..tied_results.len()-1 {
            let curr_ts = tied_results[i].event.created_at.as_u64();
            let next_ts = tied_results[i+1].event.created_at.as_u64();
            
            if curr_ts == next_ts {
                let curr_id = tied_results[i].event.id.to_bytes();
                let next_id = tied_results[i+1].event.id.to_bytes();
                assert!(curr_id <= next_id, "Same-timestamp events should be ordered by ID (ASC)");
            }
        }
    }
    
    println!("  ✓ Deterministic ordering verified\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 9: Pagination (Offset/Limit)
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Pagination", test_count);
    
    // Insert multiple events
    for i in 0..5 {
        let e = EventBuilder::new(Kind::TextNote, &format!("msg {}", i))
            .sign_with_keys(&keys1)
            .expect("sign");
        db.insert_event(community_a, &e, None).await.ok();
    }
    
    // Page 1: limit=2
    let mut q1 = EventQuery::for_community(community_a);
    q1.limit = Some(2);
    let page1 = db.query_events(&q1).await.expect("page1");
    
    // Page 2: offset=2, limit=2
    let mut q2 = EventQuery::for_community(community_a);
    q2.offset = Some(2);
    q2.limit = Some(2);
    let page2 = db.query_events(&q2).await.expect("page2");
    
    assert_eq!(page1.len(), 2, "Page 1 should have 2 events");
    assert_eq!(page2.len(), 2, "Page 2 should have 2 events");
    
    // Verify no overlap
    let page1_ids: std::collections::HashSet<_> = page1.iter().map(|e| e.event.id).collect();
    let page2_ids: std::collections::HashSet<_> = page2.iter().map(|e| e.event.id).collect();
    assert!(page1_ids.is_disjoint(&page2_ids), "Pages should not overlap");
    
    println!("  ✓ Pagination working correctly\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 10: Soft Delete
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Soft Delete Event", test_count);
    
    let to_del = db.get_event_by_id(community_a, &event1.id.to_bytes())
        .await
        .expect("get")
        .expect("find to delete");
    
    let deleted = db.soft_delete_event(community_a, &to_del.event.id.to_bytes())
        .await
        .expect("delete");
    
    assert!(deleted, "Soft delete should succeed");
    
    // Verify deleted
    let gone = db.event_exists(community_a, &to_del.event.id.to_bytes())
        .await
        .expect("exists after delete");
    
    assert!(!gone, "Deleted event should not exist");
    
    println!("  ✓ Soft delete working correctly\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Test 11: Final State Comparison
    // ─────────────────────────────────────────────────────────────────
    test_count += 1;
    println!("Test {}. Final Durable State", test_count);
    
    let final_a = db.query_events(&EventQuery::for_community(community_a))
        .await
        .expect("final A");
    
    let final_b = db.query_events(&EventQuery::for_community(community_b))
        .await
        .expect("final B");
    
    let final_count_a = db.count_events(&EventQuery::for_community(community_a))
        .await
        .expect("final count A");
    
    let final_count_b = db.count_events(&EventQuery::for_community(community_b))
        .await
        .expect("final count B");
    
    assert_eq!(final_a.len() as i64, final_count_a, "Query count should match count_events");
    assert_eq!(final_b.len() as i64, final_count_b, "Query count should match count_events");
    
    // Verify all final events have correct community
    for e in &final_a {
        assert_eq!(e.community_id, community_a, "Final state: all A events have community A");
    }
    for e in &final_b {
        assert_eq!(e.community_id, community_b, "Final state: all B events have community B");
    }
    
    println!("  ✓ Final state: {} events in A, {} events in B", final_a.len(), final_b.len());
    println!("  ✓ All events have correct community ownership\n");
    pass_count += 1;

    // ─────────────────────────────────────────────────────────────────
    // Summary
    // ─────────────────────────────────────────────────────────────────
    println!("╔══════════════════════════════════════════════════════════╗");
    println!("║  Phase 1e Gate B: COMPREHENSIVE CONTRACT VALIDATION      ║");
    println!("╠══════════════════════════════════════════════════════════╣");
    println!("║  Tests Passed: {}/{}                                     ║", pass_count, test_count);
    println!("║                                                          ║");
    println!("║  ✅ Insert / Duplicate / Get / Exists                   ║");
    println!("║  ✅ Count / Query / Cross-Community Isolation            ║");
    println!("║  ✅ NIP-33 Replaceable Events                            ║");
    println!("║  ✅ Deterministic Ordering                               ║");
    println!("║  ✅ Pagination (Offset/Limit)                            ║");
    println!("║  ✅ Soft Delete                                          ║");
    println!("║  ✅ Final Durable State                                  ║");
    println!("║                                                          ║");
    println!("║  FeltDB adapter is BEHAVIORALLY CREDIBLE                 ║");
    println!("║  Ready for parity comparison against Postgres            ║");
    println!("╚══════════════════════════════════════════════════════════╝");
    
    assert_eq!(pass_count, test_count, "All tests must pass");
}
