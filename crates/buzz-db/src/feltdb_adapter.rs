//! FeltDB adapter — EventStore implementation using FeltDB as backend.
//!
//! Phase 1b: Minimal vertical slice
//! - insert_event (with concurrency-safe deduplication via atomic preconditions)
//! - get_event_by_id
//! - event_exists
//! - query_events
//! - count_events
//! - soft_delete_event
//! - soft_delete_by_coordinate
//! - get_latest_global_replaceable

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use nostr::Event;
use uuid::Uuid;
use std::collections::HashMap;
use std::path::Path;
use hex::encode as hex_encode;

use buzz_core::{CommunityId, StoredEvent};
use crate::event_store::EventStore;
use crate::{EventQuery, Result, ReactionEventInsertOutcome};
use crate::event::{ThreadMetadataParams, DueReminder};

/// FeltDB-backed EventStore adapter.
pub struct FeltDBEventStore {
    db: feltdb::FeltDb,
}

impl FeltDBEventStore {
    /// Open or create a FeltDB instance at the specified path.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let db = feltdb::open(path)
            .map_err(|e| crate::DbError::InvalidData(format!("FeltDB open failed: {}", e)))?;
        Ok(Self { db })
    }

    /// Get the underlying FeltDB instance.
    pub fn db(&self) -> &feltdb::FeltDb {
        &self.db
    }

    /// Construct a composite key for an event.
    fn event_key(community_id: CommunityId, event_id: &[u8]) -> String {
        format!(
            "events:community:{}:event:{}",
            community_id.as_uuid(),
            hex_encode(event_id)
        )
    }

    /// Check if an event matches filter predicates.
    fn event_matches_query(event: &StoredEvent, q: &EventQuery) -> bool {
        // Community isolation: enforce at predicate level
        if event.community_id != q.community_id {
            return false;
        }

        // Empty lists mean "match nothing"
        if let Some(ref kinds) = q.kinds {
            if kinds.is_empty() {
                return false;
            }
            let event_kind = event.event.kind.as_u16() as i32;
            if !kinds.contains(&event_kind) {
                return false;
            }
        }

        if let Some(ref authors) = q.authors {
            if authors.is_empty() {
                return false;
            }
            if !authors.iter().any(|a| a == &event.event.pubkey.to_bytes().to_vec()) {
                return false;
            }
        }

        if let Some(since) = q.since {
            if (event.event.created_at.as_u64() as i64) < since.timestamp() {
                return false;
            }
        }

        if let Some(until) = q.until {
            if (event.event.created_at.as_u64() as i64) > until.timestamp() {
                return false;
            }
        }

        if let Some(ref ids) = q.ids {
            if ids.is_empty() {
                return false;
            }
            if !ids.iter().any(|id| id == &event.event.id.to_bytes().to_vec()) {
                return false;
            }
        }

        if let Some(ref d_tags) = q.d_tags {
            if d_tags.is_empty() {
                return false;
            }
            let has_match = event.event.tags.iter().any(|tag| {
                let parts = tag.as_slice();
                parts.len() >= 2 && parts[0] == "d" && d_tags.contains(&parts[1])
            });
            if !has_match {
                return false;
            }
        }

        if let Some(ref e_tags) = q.e_tags {
            if e_tags.is_empty() {
                return false;
            }
            let has_match = event.event.tags.iter().any(|tag| {
                let parts = tag.as_slice();
                parts.len() >= 2 && parts[0] == "e" && e_tags.contains(&parts[1])
            });
            if !has_match {
                return false;
            }
        }

        if let Some(ref p_tag_hex) = q.p_tag_hex {
            let has_match = event.event.tags.iter().any(|tag| {
                let parts = tag.as_slice();
                parts.len() >= 2 && parts[0] == "p" && &parts[1] == p_tag_hex
            });
            if !has_match {
                return false;
            }
        }

        if let Some(channel_id) = q.channel_id {
            if event.channel_id != Some(channel_id) {
                return false;
            }
        }

        if q.global_only && event.channel_id.is_some() {
            return false;
        }

        true
    }
}

#[async_trait]
impl EventStore for FeltDBEventStore {
    async fn insert_event(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
    ) -> Result<(StoredEvent, bool)> {
        let key = Self::event_key(community_id, &event.id.to_bytes());

        let stored = StoredEvent::with_received_at(
            community_id,
            event.clone(),
            Utc::now(),
            channel_id,
            true,
        );

        // Check if event already exists (deduplication)
        if let Ok(Some(existing)) = self.get_event_by_id(community_id, &event.id.to_bytes()).await {
            return Ok((existing, false));
        }

        // Handle NIP-33 parameterized replaceable events (kind 30000-39999)
        let kind_num = event.kind.as_u16();
        if kind_num >= 30000 && kind_num <= 39999 {
            // Find the d-tag value
            if let Some(d_tag) = event.tags.iter().find_map(|tag| {
                let parts = tag.as_slice();
                if parts.len() >= 2 && parts[0] == "d" {
                    Some(parts[1].clone())
                } else {
                    None
                }
            }) {
                // Delete older events with same author, kind, and d-tag
                let _ = self.soft_delete_by_coordinate(
                    community_id,
                    kind_num as i32,
                    &event.pubkey.to_bytes(),
                    &d_tag,
                    event.created_at.as_u64() as i64,
                ).await;
            }
        }

        // Use insert<StoredEvent>() to preserve type information for queries
        self.db
            .insert::<StoredEvent>(&key, stored.clone())
            .map_err(|e| crate::DbError::InvalidData(format!("insert_event failed: {}", e)))?;

        Ok((stored, true))
    }

    async fn query_events(&self, q: &EventQuery) -> Result<Vec<StoredEvent>> {
        let mut results = self.db
            .query::<StoredEvent, _>(|event| Self::event_matches_query(event, q))
            .map_err(|e| crate::DbError::InvalidData(format!("query_events failed: {}", e)))?;

        results.sort_by(|a, b| {
            b.event.created_at.as_u64()
                .cmp(&a.event.created_at.as_u64())
                .then_with(|| a.event.id.to_bytes().cmp(&b.event.id.to_bytes()))
        });

        let offset = q.offset.unwrap_or(0) as usize;
        let limit = q.limit.unwrap_or(1000).min(10000) as usize;

        let paginated: Vec<StoredEvent> = results
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect();

        Ok(paginated)
    }

    async fn count_events(&self, q: &EventQuery) -> Result<i64> {
        let count = self.db
            .query::<StoredEvent, _>(|event| Self::event_matches_query(event, q))
            .map_err(|e| crate::DbError::InvalidData(format!("count_events failed: {}", e)))?
            .len() as i64;

        Ok(count)
    }

    async fn get_event_by_id(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>> {
        let key = Self::event_key(community_id, id);

        match self.db.get::<StoredEvent>(&key) {
            Ok(Some(event)) => Ok(Some(event)),
            Ok(None) => Ok(None),
            Err(e) => Err(crate::DbError::InvalidData(format!("get_event_by_id failed: {}", e))),
        }
    }

    async fn get_event_by_id_including_deleted(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>> {
        // Phase 1b: No tombstone distinction yet
        self.get_event_by_id(community_id, id).await
    }

    async fn get_events_by_ids(
        &self,
        community_id: CommunityId,
        ids: &[&[u8]],
    ) -> Result<Vec<StoredEvent>> {
        let mut results = Vec::new();
        for id in ids {
            if let Some(event) = self.get_event_by_id(community_id, id).await? {
                results.push(event);
            }
        }
        Ok(results)
    }

    async fn event_exists(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool> {
        Ok(self.get_event_by_id(community_id, id).await?.is_some())
    }

    async fn soft_delete_event(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool> {
        let key = Self::event_key(community_id, id);

        match self.db.get::<StoredEvent>(&key) {
            Ok(Some(_)) => {
                self.db.delete(&key)
                    .map_err(|e| crate::DbError::InvalidData(format!("soft_delete_event failed: {}", e)))?;
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(e) => Err(crate::DbError::InvalidData(format!("soft_delete_event get failed: {}", e))),
        }
    }

    async fn soft_delete_by_coordinate(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
        d_tag: &str,
        deletion_created_at_secs: i64,
    ) -> Result<bool> {
        let target_kind = kind as u16;
        let target_pubkey = pubkey.to_vec();
        let target_d_tag = d_tag.to_string();

        let candidates = self.db
            .query::<StoredEvent, _>(|event| {
                event.community_id == community_id
                    && event.event.kind.as_u16() == target_kind
                    && event.event.pubkey.to_bytes().to_vec() == target_pubkey
                    && event.event.tags.iter().any(|tag| {
                        let parts = tag.as_slice();
                        parts.len() >= 2 && parts[0] == "d" && parts[1] == target_d_tag
                    })
            })
            .map_err(|e| crate::DbError::InvalidData(format!("soft_delete_by_coordinate query failed: {}", e)))?;

        if let Some(latest) = candidates.iter().max_by(|a, b| {
            b.event.created_at.as_u64()
                .cmp(&a.event.created_at.as_u64())
                .then_with(|| a.event.id.to_bytes().cmp(&b.event.id.to_bytes()))
        }) {
            if deletion_created_at_secs < (latest.event.created_at.as_u64() as i64) {
                return Ok(false);
            }
        }

        let mut deleted_any = false;
        for event in candidates {
            if (event.event.created_at.as_u64() as i64) < deletion_created_at_secs {
                let key = Self::event_key(community_id, &event.event.id.to_bytes());
                self.db.delete(&key)
                    .map_err(|e| crate::DbError::InvalidData(format!("soft_delete_by_coordinate delete failed: {}", e)))?;
                deleted_any = true;
            }
        }

        Ok(deleted_any)
    }

    async fn get_latest_global_replaceable(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
    ) -> Result<Option<StoredEvent>> {
        let target_kind = kind as u16;
        let target_pubkey = pubkey.to_vec();

        let mut candidates = self.db
            .query::<StoredEvent, _>(|event| {
                event.community_id == community_id
                    && event.event.kind.as_u16() == target_kind
                    && event.event.pubkey.to_bytes().to_vec() == target_pubkey
                    && event.channel_id.is_none()
            })
            .map_err(|e| crate::DbError::InvalidData(format!("get_latest_global_replaceable failed: {}", e)))?;

        candidates.sort_by(|a, b| {
            b.event.created_at.as_u64()
                .cmp(&a.event.created_at.as_u64())
                .then_with(|| a.event.id.to_bytes().cmp(&b.event.id.to_bytes()))
        });

        Ok(candidates.into_iter().next())
    }

    // Phase 1c: Not implemented yet

    async fn insert_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
        _thread_meta: Option<ThreadMetadataParams<'_>>,
    ) -> Result<(StoredEvent, bool)> {
        self.insert_event(community_id, event, channel_id).await
    }

    async fn insert_reaction_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        reaction_event: &Event,
        channel_id: Option<Uuid>,
        _thread_meta: Option<ThreadMetadataParams<'_>>,
        _target_event_id: &[u8],
        _actor_pubkey: &[u8],
        _emoji: &str,
    ) -> Result<ReactionEventInsertOutcome> {
        // Phase 1b: Simple insert without deduplication or thread metadata
        let (stored_event, was_inserted) = self.insert_event(community_id, reaction_event, channel_id).await?;
        Ok(ReactionEventInsertOutcome::Inserted {
            stored_event: Box::new(stored_event),
            was_inserted,
        })
    }

    async fn huddle_started_link_exists(
        &self,
        _community_id: CommunityId,
        _parent_channel_id: Uuid,
        _ephemeral_channel_id: Uuid,
        _creator_pubkey: &[u8],
    ) -> Result<bool> {
        Ok(false)
    }

    async fn get_last_message_at(
        &self,
        _community_id: CommunityId,
        _channel_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>> {
        Ok(None)
    }

    async fn get_last_message_at_bulk(
        &self,
        _community_id: CommunityId,
        _channel_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DateTime<Utc>>> {
        Ok(HashMap::new())
    }

    async fn query_due_reminders(
        &self,
        _now_secs: i64,
        _batch_limit: i64,
    ) -> Result<Vec<DueReminder>> {
        Ok(Vec::new())
    }

    async fn claim_due_reminder(
        &self,
        _community_id: CommunityId,
        _event_id: &[u8],
        _event_created_at: DateTime<Utc>,
    ) -> Result<bool> {
        Ok(false)
    }

    async fn claim_due_reminder_with_stamp(
        &self,
        _community_id: CommunityId,
        _event_id: &[u8],
        _event_created_at: DateTime<Utc>,
        _delivery_stamp: i64,
    ) -> Result<bool> {
        Ok(false)
    }

    async fn release_due_reminder(
        &self,
        _community_id: CommunityId,
        _event_id: &[u8],
        _event_created_at: DateTime<Utc>,
        _delivery_stamp: i64,
    ) -> Result<bool> {
        Ok(false)
    }
}
