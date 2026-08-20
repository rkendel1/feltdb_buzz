//! EventStore trait — the Buzz-level contract for durable event storage.
//!
//! This trait represents what Buzz actually needs from a persistent event backend.
//! It is NOT a generic database abstraction — it's specific to Buzz's event model
//! and semantics. Different implementations (Postgres, FeltDB, etc.) provide
//! this contract and nothing more.
//!
//! All filtering/pagination/community-scoping is expressed in the contract.
//! Implementations are responsible for enforcing these boundaries.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use nostr::Event;
use uuid::Uuid;

use buzz_core::CommunityId;
use crate::{EventQuery, Result, ReactionEventInsertOutcome};
use crate::StoredEvent;

/// EventStore trait — durable event persistence.
///
/// All event operations go through this trait. Implementations must:
/// - Preserve event IDs, signatures, timestamps, and content exactly
/// - Enforce community isolation (queries must be scoped to a community)
/// - Handle deduplication (duplicate writes with same ID return idempotently)
/// - Support Nostr filtering semantics (kinds, authors, since/until, tags, etc.)
/// - Provide deterministic pagination (before_id cursor ordering)
/// - Handle replaceable and parameterized replaceable events
/// - Track deletion semantics (soft deletes, tombstones)
#[async_trait]
pub trait EventStore: Send + Sync {
    /// Insert a Nostr event.
    ///
    /// Returns `(StoredEvent, was_inserted)` — `was_inserted` is false on duplicate
    /// (same event ID in the same community).
    ///
    /// Rejects AUTH events (kind 22242) and ephemeral kinds (20000–29999).
    /// Rejects if event signature is invalid.
    ///
    /// Note: Returns Ok even if the event would violate Buzz-specific constraints
    /// (channel access, moderation, etc.). Those are application-layer checks.
    /// This trait only checks fundamental invariants (auth, ephemeral, signature).
    async fn insert_event(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
    ) -> Result<(StoredEvent, bool)>;

    /// Query events matching a filter.
    ///
    /// Returns events in reverse chronological order (newest first),
    /// constrained by the EventQuery (kinds, authors, since/until, limit, offset, etc.).
    ///
    /// The filter includes:
    /// - community_id: tenant boundary (always enforced)
    /// - channel_id: optional channel scope
    /// - kinds: event kind filter
    /// - pubkey: single author filter
    /// - authors: multi-author filter (OR semantics)
    /// - since/until: timestamp range
    /// - ids: event ID filter (OR semantics)
    /// - d_tags: NIP-33 coordinate filter
    /// - e_tags: referenced event filter
    /// - p_tag_hex: person mention filter
    /// - limit/offset: pagination
    /// - before_id: keyset cursor (for stable pagination across deletes)
    /// - other filtering constraints
    ///
    /// Implementations should push as much filtering as possible to the storage layer.
    async fn query_events(&self, q: &EventQuery) -> Result<Vec<StoredEvent>>;

    /// Count events matching a filter.
    ///
    /// Same filter semantics as `query_events`, but returns count only.
    /// Used as fallback when result set is large and pagination is expensive.
    async fn count_events(&self, q: &EventQuery) -> Result<i64>;

    /// Get a single event by ID.
    ///
    /// Returns None if the event does not exist or is soft-deleted.
    async fn get_event_by_id(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>>;

    /// Get a single event by ID, including soft-deleted events.
    ///
    /// Used for deletion tombstone lookups (checking if an event was deleted).
    async fn get_event_by_id_including_deleted(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<Option<StoredEvent>>;

    /// Get multiple events by IDs in a single query.
    ///
    /// Returns events that exist (excludes soft-deleted events).
    /// Order is undefined — caller must re-sort if order matters.
    async fn get_events_by_ids(
        &self,
        community_id: CommunityId,
        ids: &[Vec<u8>],
    ) -> Result<Vec<StoredEvent>>;

    /// Check if an event exists (not soft-deleted).
    async fn event_exists(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool>;

    /// Soft-delete an event by ID.
    ///
    /// Returns true if the event was deleted, false if it didn't exist.
    ///
    /// Soft-delete preserves the event in the storage layer (for audit/recovery)
    /// but marks it as deleted so queries exclude it (except tombstone lookups).
    async fn soft_delete_event(
        &self,
        community_id: CommunityId,
        id: &[u8],
    ) -> Result<bool>;

    /// Soft-delete all events matching a coordinate (NIP-33 parameterized replaceable).
    ///
    /// For a given (kind, pubkey, d_tag) triple, deletes all older events with
    /// that coordinate, keeping only the most recent one if `keep_latest` is true.
    ///
    /// Used for replaceable event semantics.
    async fn soft_delete_by_coordinate(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
        d_tag: Option<&str>,
        keep_latest: bool,
    ) -> Result<i64>; // Returns count deleted

    /// Get the latest global replaceable event for a kind/pubkey pair.
    ///
    /// Global replaceable events (kind 0, 3, 10000–19999) have one current value
    /// per author, updated by the most recent timestamp.
    async fn get_latest_global_replaceable(
        &self,
        community_id: CommunityId,
        kind: i32,
        pubkey: &[u8],
    ) -> Result<Option<StoredEvent>>;

    /// Insert an event with thread metadata.
    ///
    /// Used for threaded events (replies, reactions, etc.) where the thread
    /// structure must be tracked and counted.
    ///
    /// Returns the stored event. Thread counters (reply_count, descendant_count)
    /// on the root are the caller's responsibility.
    async fn insert_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
    ) -> Result<StoredEvent>;

    /// Insert a reaction event with thread metadata.
    ///
    /// Reactions are special: they must not duplicate on (target, actor, emoji).
    /// Deduplication is checked against the database, not just by event ID.
    ///
    /// Returns the outcome:
    /// - TargetMissing: target event doesn't exist in this community
    /// - Duplicate: identical (target, actor, emoji) reaction already exists
    /// - Inserted: reaction stored successfully
    async fn insert_reaction_event_with_thread_metadata(
        &self,
        community_id: CommunityId,
        event: &Event,
        channel_id: Option<Uuid>,
    ) -> Result<ReactionEventInsertOutcome>;

    /// Check if a huddle-start event links to an ephemeral channel.
    ///
    /// Verifies that `parent_channel_id` has a creator-signed huddle-start event
    /// (kind 48100) that references `ephemeral_channel_id` in its content.
    ///
    /// This is used to validate ephemeral huddle channels.
    async fn huddle_started_link_exists(
        &self,
        community_id: CommunityId,
        parent_channel_id: Uuid,
        ephemeral_channel_id: Uuid,
        creator_pubkey: &[u8],
    ) -> Result<bool>;

    /// Get the timestamp of the last message in a channel.
    ///
    /// Used for "new messages since" indicators.
    async fn get_last_message_at(
        &self,
        community_id: CommunityId,
        channel_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>>;

    /// Get the timestamp of the last message in multiple channels.
    ///
    /// Bulk version for efficiency.
    async fn get_last_message_at_bulk(
        &self,
        community_id: CommunityId,
        channel_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, DateTime<Utc>)>>;

    /// Query due reminders (kind 30300 events).
    ///
    /// Reminders have a `not_before` timestamp; this returns all reminders
    /// in a community whose not_before <= now.
    ///
    /// Used for reminder delivery scheduling.
    async fn query_due_reminders(
        &self,
        community_id: CommunityId,
        limit: i64,
    ) -> Result<Vec<StoredEvent>>;

    /// Atomically claim a due reminder for processing.
    ///
    /// Claims the reminder event by writing a read marker, preventing concurrent
    /// consumers from processing the same reminder twice.
    ///
    /// Returns Some(event) if claimed, None if already claimed by another consumer.
    async fn claim_due_reminder(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
    ) -> Result<Option<StoredEvent>>;

    /// Atomically claim a reminder with a timestamp marker.
    ///
    /// Like `claim_due_reminder` but also records the claim timestamp.
    async fn claim_due_reminder_with_stamp(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
        stamp: DateTime<Utc>,
    ) -> Result<Option<StoredEvent>>;

    /// Release a claimed reminder (unlock it for reprocessing).
    ///
    /// Used when reminder processing fails and the reminder should be retried.
    async fn release_due_reminder(
        &self,
        community_id: CommunityId,
        event_id: &[u8],
    ) -> Result<()>;
}
