//! Phase 1d: Community Isolation Regression Tests
//!
//! Proves that community ownership is enforced at all access paths.
//! Tests both directions and cross-community rejection.

use nostr::{EventBuilder, Keys, Kind};
use uuid::Uuid;

use buzz_core::CommunityId;
use crate::event_store::EventStore;
use crate::EventQuery;

/// Community A cannot see Community B's events
pub async fn test_community_a_isolation_from_b<S: EventStore>(
    store: &S,
) -> Result<(), String> {
    let community_a = CommunityId::from_uuid(Uuid::new_v4());
    let community_b = CommunityId::from_uuid(Uuid::new_v4());
    let keys_a = Keys::generate();
    let keys_b = Keys::generate();

    // Community A: insert 2 events
    let event_a1 = EventBuilder::new(Kind::TextNote, "message from A user 1")
        .sign_with_keys(&keys_a)
        .map_err(|e| format!("Failed to sign event_a1: {}", e))?;

    let event_a2 = EventBuilder::new(Kind::TextNote, "message from A user 2")
        .sign_with_keys(&keys_b)
        .map_err(|e| format!("Failed to sign event_a2: {}", e))?;

    let (_stored_a1, inserted_a1) = store
        .insert_event(community_a, &event_a1, None)
        .await
        .map_err(|e| format!("Failed to insert event_a1: {}", e))?;

    let (_stored_a2, inserted_a2) = store
        .insert_event(community_a, &event_a2, None)
        .await
        .map_err(|e| format!("Failed to insert event_a2: {}", e))?;

    if !inserted_a1 || !inserted_a2 {
        return Err("Events should insert into community A".to_string());
    }

    // Community B: insert 2 events
    let event_b1 = EventBuilder::new(Kind::TextNote, "message from B user 1")
        .sign_with_keys(&keys_a)
        .map_err(|e| format!("Failed to sign event_b1: {}", e))?;

    let event_b2 = EventBuilder::new(Kind::TextNote, "message from B user 2")
        .sign_with_keys(&keys_b)
        .map_err(|e| format!("Failed to sign event_b2: {}", e))?;

    let (_stored_b1, inserted_b1) = store
        .insert_event(community_b, &event_b1, None)
        .await
        .map_err(|e| format!("Failed to insert event_b1: {}", e))?;

    let (_stored_b2, inserted_b2) = store
        .insert_event(community_b, &event_b2, None)
        .await
        .map_err(|e| format!("Failed to insert event_b2: {}", e))?;

    if !inserted_b1 || !inserted_b2 {
        return Err("Events should insert into community B".to_string());
    }

    // Community A queries: should see only A's events
    let query_a = EventQuery::for_community(community_a);
    let results_a = store
        .query_events(&query_a)
        .await
        .map_err(|e| format!("Failed to query community A: {}", e))?;

    if results_a.len() != 2 {
        return Err(format!(
            "Community A should see exactly 2 events, saw {}",
            results_a.len()
        ));
    }

    // Community B queries: should see only B's events
    let query_b = EventQuery::for_community(community_b);
    let results_b = store
        .query_events(&query_b)
        .await
        .map_err(|e| format!("Failed to query community B: {}", e))?;

    if results_b.len() != 2 {
        return Err(format!(
            "Community B should see exactly 2 events, saw {}",
            results_b.len()
        ));
    }

    // Verify A doesn't see B's events by event ID
    for stored_b in &results_b {
        if let Ok(found) = store
            .get_event_by_id(community_a, &stored_b.event.id.to_bytes())
            .await
        {
            if found.is_some() {
                return Err("Community A must not see events from community B".to_string());
            }
        }
    }

    // Verify B doesn't see A's events by event ID
    for stored_a in &results_a {
        if let Ok(found) = store
            .get_event_by_id(community_b, &stored_a.event.id.to_bytes())
            .await
        {
            if found.is_some() {
                return Err("Community B must not see events from community A".to_string());
            }
        }
    }

    Ok(())
}

/// Same event ID inserted into different communities remains isolated
pub async fn test_same_event_id_isolation<S: EventStore>(
    store: &S,
) -> Result<(), String> {
    let community_a = CommunityId::from_uuid(Uuid::new_v4());
    let community_b = CommunityId::from_uuid(Uuid::new_v4());
    let keys = Keys::generate();

    // Create a single event
    let event = EventBuilder::new(Kind::TextNote, "shared event")
        .sign_with_keys(&keys)
        .map_err(|e| format!("Failed to sign event: {}", e))?;

    // Insert into community A
    let (stored_a, inserted_a) = store
        .insert_event(community_a, &event, None)
        .await
        .map_err(|e| format!("Failed to insert into A: {}", e))?;

    if !inserted_a {
        return Err("Event should insert into community A".to_string());
    }

    // Insert same event into community B
    let (stored_b, inserted_b) = store
        .insert_event(community_b, &event, None)
        .await
        .map_err(|e| format!("Failed to insert into B: {}", e))?;

    if !inserted_b {
        return Err("Same event should insert into community B (different community)".to_string());
    }

    // Verify: A's get sees A's copy
    let found_a = store
        .get_event_by_id(community_a, &event.id.to_bytes())
        .await
        .map_err(|e| format!("Failed to get from A: {}", e))?;

    if found_a.is_none() || found_a.as_ref().unwrap().community_id != community_a {
        return Err("Community A should see its own copy".to_string());
    }

    // Verify: B's get sees B's copy
    let found_b = store
        .get_event_by_id(community_b, &event.id.to_bytes())
        .await
        .map_err(|e| format!("Failed to get from B: {}", e))?;

    if found_b.is_none() || found_b.as_ref().unwrap().community_id != community_b {
        return Err("Community B should see its own copy".to_string());
    }

    // Verify stored metadata matches community ownership
    if stored_a.community_id != community_a {
        return Err("Stored event in A should have A's community_id".to_string());
    }

    if stored_b.community_id != community_b {
        return Err("Stored event in B should have B's community_id".to_string());
    }

    Ok(())
}

/// Query with different predicates doesn't leak across communities
pub async fn test_filtered_query_isolation<S: EventStore>(
    store: &S,
) -> Result<(), String> {
    let community_a = CommunityId::from_uuid(Uuid::new_v4());
    let community_b = CommunityId::from_uuid(Uuid::new_v4());
    let keys = Keys::generate();

    // Community A: insert 3 text notes
    for i in 0..3 {
        let event = EventBuilder::new(Kind::TextNote, &format!("message {} from A", i))
            .sign_with_keys(&keys)
            .map_err(|e| format!("Failed to sign: {}", e))?;

        let (_stored, inserted) = store
            .insert_event(community_a, &event, None)
            .await
            .map_err(|e| format!("Insert failed: {}", e))?;

        if !inserted {
            return Err("Events should insert".to_string());
        }
    }

    // Community B: insert 2 text notes
    for i in 0..2 {
        let event = EventBuilder::new(Kind::TextNote, &format!("message {} from B", i))
            .sign_with_keys(&keys)
            .map_err(|e| format!("Failed to sign: {}", e))?;

        let (_stored, inserted) = store
            .insert_event(community_b, &event, None)
            .await
            .map_err(|e| format!("Insert failed: {}", e))?;

        if !inserted {
            return Err("Events should insert".to_string());
        }
    }

    // Query A for Kind::TextNote
    let mut query_a = EventQuery::for_community(community_a);
    query_a.kinds = Some(vec![1i32]); // Kind::TextNote = 1
    let results_a = store
        .query_events(&query_a)
        .await
        .map_err(|e| format!("Query A failed: {}", e))?;

    if results_a.len() != 3 {
        return Err(format!(
            "Community A should see 3 text notes, saw {}",
            results_a.len()
        ));
    }

    // Query B for Kind::TextNote
    let mut query_b = EventQuery::for_community(community_b);
    query_b.kinds = Some(vec![1i32]);
    let results_b = store
        .query_events(&query_b)
        .await
        .map_err(|e| format!("Query B failed: {}", e))?;

    if results_b.len() != 2 {
        return Err(format!(
            "Community B should see 2 text notes, saw {}",
            results_b.len()
        ));
    }

    // Query A for non-existent kind (should return 0)
    let mut query_a_empty = EventQuery::for_community(community_a);
    query_a_empty.kinds = Some(vec![5i32]); // Kind::Deletion = 5
    let results_a_empty = store
        .query_events(&query_a_empty)
        .await
        .map_err(|e| format!("Query A empty failed: {}", e))?;

    if results_a_empty.len() != 0 {
        return Err(format!(
            "Community A should see 0 deletions, saw {}",
            results_a_empty.len()
        ));
    }

    Ok(())
}
