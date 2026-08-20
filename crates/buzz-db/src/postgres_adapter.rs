//! PostgreSQL adapter — EventStore implementation for Postgres.
//!
//! This is a thin wrapper around the existing event.rs Postgres functions.
//! It does not change any behavior — it simply exposes the current Postgres
//! implementation through the EventStore trait.
//!
//! The adapter is intentionally minimal. Existing Postgres-specific behavior
//! is preserved exactly as-is. If there are quirks, they surface here as-is.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use nostr::Event;
use sqlx::PgPool;
use uuid::Uuid;
use std::collections::HashMap;

use buzz_core::CommunityId;
use crate::event_store::EventStore;
use crate::{EventQuery, Result, ReactionEventInsertOutcome};
use crate::StoredEvent;
use crate::event::{ThreadMetadataParams, DueReminder};

/// PostgreSQL EventStore adapter.
///
/// Wraps the existing Postgres event.rs functions and exposes them
/// through the EventStore trait.
pub struct PostgresEventStore {
    /// Postgres connection pool.
    pool: PgPool,
}

impl PostgresEventStore {
    /// Create a new Postgres adapter from a connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Get the underlying Postgres pool.
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

#[async_trait]
impl EventStore for PostgresEventStore {
    async fn insert_event(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
    ) -> Result<(StoredEvent, bool)> {
        crate::event::insert_event(&self.pool, community_id, event, channel_id).await
    }

    async fn query_events(&self, q: &EventQuery) -> Result<Vec<StoredEvent>> {
        crate::event::query_events(&self.pool, q).await
    }

    async fn count_events(&self, q: &EventQuery) -> Result<i64> {
        crate::event::count_events(&self.pool, q).await
    }

    async fn get_event_by_id(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>> {
        crate::event::get_event_by_id(&self.pool, community_id, id).await
    }

    async fn get_event_by_id_including_deleted(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>> {
        crate::event::get_event_by_id_including_deleted(&self.pool, community_id, id).await
    }

    async fn get_events_by_ids(
        &self,
        community_id: CommunityId,
        ids: &[&[u8]],
    ) -> Result<Vec<StoredEvent>> {
        crate::event::get_events_by_ids(&self.pool, community_id, ids).await
    }

    async fn event_exists(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool> {
        let event = self.get_event_by_id(community_id, id).await?;
        Ok(event.is_some())
    }

    async fn soft_delete_event(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool> {
        crate::event::soft_delete_event(&self.pool, community_id, id).await
    }

    async fn soft_delete_by_coordinate(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
        d_tag: &str,
        deletion_created_at_secs: i64,
    ) -> Result<bool> {
        crate::event::soft_delete_by_coordinate(
            &self.pool,
            community_id,
            kind,
            pubkey,
            d_tag,
            deletion_created_at_secs,
        )
        .await
    }

    async fn get_latest_global_replaceable(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
    ) -> Result<Option<StoredEvent>> {
        crate::event::get_latest_global_replaceable(&self.pool, community_id, kind, pubkey).await
    }

    async fn insert_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
        thread_meta: Option<ThreadMetadataParams<'_>>,
    ) -> Result<(StoredEvent, bool)> {
        crate::event::insert_event_with_thread_metadata(&self.pool, community_id, event, channel_id, thread_meta).await
    }

    async fn insert_reaction_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        reaction_event: &Event,
        channel_id: Option<Uuid>,
        thread_meta: Option<ThreadMetadataParams<'_>>,
        target_event_id: &[u8],
        actor_pubkey: &[u8],
        emoji: &str,
    ) -> Result<ReactionEventInsertOutcome> {
        crate::event::insert_reaction_event_with_thread_metadata(
            &self.pool,
            community_id,
            reaction_event,
            channel_id,
            thread_meta,
            target_event_id,
            actor_pubkey,
            emoji,
        ).await
    }

    async fn huddle_started_link_exists(
        &self,
        community_id: CommunityId,
        parent_channel_id: Uuid,
        ephemeral_channel_id: Uuid,
        creator_pubkey: &[u8],
    ) -> Result<bool> {
        crate::event::huddle_started_link_exists(
            &self.pool,
            community_id,
            parent_channel_id,
            ephemeral_channel_id,
            creator_pubkey,
        )
        .await
    }

    async fn get_last_message_at(
        &self,
        community_id: CommunityId,
        channel_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>> {
        crate::event::get_last_message_at(&self.pool, community_id, channel_id).await
    }

    async fn get_last_message_at_bulk(
        &self,
        community_id: CommunityId,
        channel_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DateTime<Utc>>> {
        crate::event::get_last_message_at_bulk(&self.pool, community_id, channel_ids).await
    }

    async fn query_due_reminders(
        &self,
        now_secs: i64,
        batch_limit: i64,
    ) -> Result<Vec<DueReminder>> {
        crate::event::query_due_reminders(&self.pool, now_secs, batch_limit).await
    }

    async fn claim_due_reminder(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
        event_created_at: DateTime<Utc>,
    ) -> Result<bool> {
        crate::event::claim_due_reminder(&self.pool, community_id, event_id, event_created_at).await
    }

    async fn claim_due_reminder_with_stamp(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
        event_created_at: DateTime<Utc>,
        delivery_stamp: i64,
    ) -> Result<bool> {
        crate::event::claim_due_reminder_with_stamp(&self.pool, community_id, event_id, event_created_at, delivery_stamp).await
    }

    async fn release_due_reminder(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
        event_created_at: DateTime<Utc>,
        delivery_stamp: i64,
    ) -> Result<bool> {
        crate::event::release_due_reminder(&self.pool, community_id, event_id, event_created_at, delivery_stamp).await
    }
}
