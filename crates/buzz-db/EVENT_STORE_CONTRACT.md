# EventStore Contract

This document specifies the `EventStore` trait — the durable event persistence contract that all Buzz storage implementations must provide.

## Overview

The `EventStore` trait represents what Buzz actually needs from a persistent event backend. It is **not** a generic database abstraction. It is specific to Buzz's event model, Nostr semantics, and community isolation requirements.

Different implementations (Postgres, FeltDB, etc.) provide this contract and nothing more. The trait surface exposes Buzz operations, not database operations.

## Design Principles

### 1. Preserve Nostr Semantics Exactly

- Event IDs are immutable and unique identifiers
- Signatures are preserved byte-for-byte
- Timestamps are preserved exactly as provided
- Content is stored verbatim (no transformation)
- Tags are stored in their original array form
- Kinds are stored as provided
- Pubkeys are hex strings normalized to lowercase

### 2. Community Isolation is Mandatory

Every operation includes or derives a `CommunityId`. Storage implementations **must** enforce this boundary:

- No query can leak events from one community to another
- Deduplication is per-community (same event ID in different communities is allowed)
- Tenant boundaries are non-negotiable

### 3. Deterministic Ordering

Events are ordered by:
1. `created_at DESC` (most recent first) — canonical Nostr ordering
2. Event `id` as tiebreaker (when `created_at` is identical)

This ordering is used for:
- Pagination via keyset cursors (`before_id`)
- Stable result sets across deletions
- Deterministic handling of clock-skew events

### 4. Deduplication is Per-Community Per-ID

Inserting an event with an ID that already exists in the same community:
- Returns the existing `StoredEvent`
- Sets `was_inserted = false`
- Does not modify the existing event
- Idempotent: inserting the same event 3 times returns the same result

### 5. Deletion Semantics

Soft deletions (`soft_delete_event`) mark an event as deleted without removing it:
- Deleted events do not appear in query results
- Deleted events do not appear in counts
- Deleted events **do** appear in tombstone lookups (`get_event_by_id_including_deleted`)
- Tombstone lookups prove deletion for NIP-5 deletion handling

### 6. No Transactions Required

The `EventStore` trait does not expose database transactions. Implementations are responsible for atomic operations:

- Single event insert is atomic
- Thread metadata updates are atomic (paired with insert)
- Reaction emoji deduplication is atomic
- Multiple sequential operations are **not** transactional

Application code that needs multi-event atomicity must implement that at a higher level.

## Core Operations

### Insert

```rust
async fn insert_event(
    &self,
    community_id: CommunityId,
    event: &Event,
    channel_id: Option<Uuid>,
) -> Result<(StoredEvent, bool)>
```

**Semantics:**
- Rejects AUTH events (kind 22242) — never stored
- Rejects ephemeral events (kinds 20000–29999) — Redis-only
- Validates signature (implementation-dependent enforcement)
- Returns deduplication state (`was_inserted`)

**Community Scoping:**
- Scoped to `community_id`

**Idempotency:**
- Same event ID → same result
- Safe to retry

### Query

```rust
async fn query_events(&self, q: &EventQuery) -> Result<Vec<StoredEvent>>
```

**Semantics:**
- Returns non-deleted events
- Ordered by `created_at DESC, id ASC` (canonical Nostr ordering)
- Respects all filter constraints simultaneously (AND semantics)
- Handles multi-value filters with OR semantics (e.g., `ids: ["a", "b"]` means ID a OR ID b)

**Filters:**

| Filter | Semantics |
|--------|-----------|
| `kinds` | Event kinds match any in the list (OR) |
| `authors` / `pubkey` | Authors match any in the list (OR) |
| `ids` | Event IDs match any in the list (OR) |
| `since` | `created_at >= since` |
| `until` | `created_at <= until` |
| `d_tags` | NIP-33 `d` tag matches any in the list (OR) |
| `e_tags` | Event has an `e` tag matching any in the list (OR) |
| `p_tag_hex` | Event has a `p` tag mentioning this pubkey |
| `channel_id` | Event is in this channel (optional; include global-only filter enforcement) |
| `channel_ids` | Event is in any of these channels OR is global |
| `limit` / `offset` | Pagination |
| `before_id` | Keyset cursor: exclude events at or after `(until, before_id)` |
| `shared_gated_reader` | Visibility filter for shared-gated events |
| `global_only` | Only return global events (channel_id IS NULL) |

**Pagination:**
- `limit` is clamped to `DEFAULT_MAX_PAGE_LIMIT` (1000) by default
- `offset` is applied after filtering (SKIP semantics)
- `before_id` keyset cursor enables stable pagination across deletions

### Count

```rust
async fn count_events(&self, q: &EventQuery) -> Result<i64>
```

**Semantics:**
- Same filters as `query_events`
- Returns count only (no result set)
- Used when client requests COUNT instead of EVENT messages

### Get by ID

```rust
async fn get_event_by_id(
    &self,
    community_id: CommunityId,
    id: &[u8],
) -> Result<Option<StoredEvent>>
```

**Semantics:**
- Community-scoped lookup
- Returns None if deleted

### Get by ID Including Deleted

```rust
async fn get_event_by_id_including_deleted(
    &self,
    community_id: CommunityId,
    id: &[u8],
) -> Result<Option<StoredEvent>>
```

**Semantics:**
- Community-scoped lookup
- Returns event even if soft-deleted
- Used for deletion tombstone verification

### Get Multiple Events

```rust
async fn get_events_by_ids(
    &self,
    community_id: CommunityId,
    ids: &[&[u8]],
) -> Result<Vec<StoredEvent>>
```

**Semantics:**
- Bulk fetch by event IDs
- Excludes deleted events
- Order is undefined (caller re-sorts if needed)
- Community-scoped

## Deletion & Replacement

### Soft Delete

```rust
async fn soft_delete_event(
    &self,
    community_id: CommunityId,
    id: &[u8],
) -> Result<bool>
```

**Semantics:**
- Mark event as deleted (preserves in storage for audit)
- Returns true if deleted, false if not found
- Idempotent: deleting twice returns true then false (or both false, implementation-dependent)

### Delete by Coordinate (NIP-33)

```rust
async fn soft_delete_by_coordinate(
    &self,
    community_id: CommunityId,
    kind: i32,
    pubkey: &[u8],
    d_tag: &str,
    deletion_created_at_secs: i64,
) -> Result<bool>
```

**Semantics:**
- For NIP-33 parameterized replaceable events (kinds 30000–39999)
- Deletes older events with the same (kind, pubkey, d_tag) coordinate
- The deletion timestamp (`deletion_created_at_secs`) is compared against existing event timestamps
- If a newer event (by `created_at`) already exists, deletion is ignored (returns false)
- If an older event exists, it is deleted (returns true)
- Used when a new NIP-33 event arrives and must supersede older ones

**Ordering:**
- Uses NIP-33 canonical ordering: `created_at DESC, id ASC`
- The "latest" event is the most recent by timestamp, with ID as tiebreaker

### Get Latest Global Replaceable

```rust
async fn get_latest_global_replaceable(
    &self,
    community_id: CommunityId,
    kind: i32,
    pubkey: &[u8],
) -> Result<Option<StoredEvent>>
```

**Semantics:**
- For global replaceable events (kind 0, 3, 10000–19999)
- Returns the most recent by (created_at DESC, id ASC)
- Used for profile fetches, follow list fetches, etc.

## Thread Metadata

### Insert with Thread Metadata

```rust
async fn insert_event_with_thread_metadata(
    &self,
    community_id: CommunityId,
    event: &Event,
    channel_id: Option<Uuid>,
    thread_meta: Option<ThreadMetadataParams<'_>>,
) -> Result<(StoredEvent, bool)>
```

**Semantics:**
- Insert event + update thread metadata atomically
- `thread_meta` contains: parent event ID, thread root ID, reply count adjustment, etc.
- Returns `(StoredEvent, was_inserted)`
- Thread counters (reply_count, descendant_count) are managed by the caller

### Insert Reaction with Deduplication

```rust
async fn insert_reaction_event_with_thread_metadata(
    &self,
    community_id: CommunityId,
    reaction_event: &Event,
    channel_id: Option<Uuid>,
    thread_meta: Option<ThreadMetadataParams<'_>>,
    target_event_id: &[u8],
    actor_pubkey: &[u8],
    emoji: &str,
) -> Result<ReactionEventInsertOutcome>
```

**Semantics:**
- Reactions are deduplicated on (target_event_id, actor_pubkey, emoji)
- Returns:
  - `TargetMissing`: target event doesn't exist in this community
  - `Duplicate`: reaction already exists (idempotent)
  - `Inserted`: new reaction stored

**Constraints:**
- Cross-community reactions are rejected (TargetMissing)
- Multiple reactions by the same actor on the same event are allowed
- Only identical (target, actor, emoji) reactions are duplicates

## Validation

### Huddle Link Existence

```rust
async fn huddle_started_link_exists(
    &self,
    community_id: CommunityId,
    parent_channel_id: Uuid,
    ephemeral_channel_id: Uuid,
    creator_pubkey: &[u8],
) -> Result<bool>
```

**Semantics:**
- Checks if an ephemeral huddle channel is linked to its parent
- Returns true if a kind:48100 (huddle-start) event exists in `parent_channel_id`:
  - Signed by `creator_pubkey`
  - Content contains `"ephemeral_channel_id": "<uuid>"`
  - Not soft-deleted
- Used to validate ephemeral huddle channel lifecycle

### Event Exists

```rust
async fn event_exists(
    &self,
    community_id: CommunityId,
    id: &[u8],
) -> Result<bool>
```

**Semantics:**
- Returns true if event exists and is not deleted
- Community-scoped

## Channel Operations

### Get Last Message Timestamp

```rust
async fn get_last_message_at(
    &self,
    community_id: CommunityId,
    channel_id: Uuid,
) -> Result<Option<DateTime<Utc>>>
```

**Semantics:**
- Returns the most recent `created_at` for non-deleted events in channel
- Used for "new messages since" indicators
- Community-scoped

### Get Last Message Timestamps (Bulk)

```rust
async fn get_last_message_at_bulk(
    &self,
    community_id: CommunityId,
    channel_ids: &[Uuid],
) -> Result<HashMap<Uuid, DateTime<Utc>>>
```

**Semantics:**
- Bulk version for efficiency
- Returns map of channel_id -> last_at
- Missing channels (no events) are omitted from result
- Community-scoped

## Reminders (Clock-Based Events)

### Query Due Reminders

```rust
async fn query_due_reminders(
    &self,
    now_secs: i64,
    batch_limit: i64,
) -> Result<Vec<DueReminder>>
```

**Semantics:**
- Returns kind:30300 events where `not_before <= now_secs`
- Returns at most `batch_limit` results
- Ordered by canonical Nostr ordering: `created_at DESC, id ASC`
- Deduplicated by (community_id, pubkey, d_tag) — returns the latest for each coordinate
- Includes all communities (not scoped to one)
- `DueReminder` includes: community_id, pubkey, event content, etc.

### Claim Reminder

```rust
async fn claim_due_reminder(
    &self,
    community_id: CommunityId,
    event_id: &[u8],
    event_created_at: DateTime<Utc>,
) -> Result<bool>
```

**Semantics:**
- Atomically mark reminder as claimed (delivered)
- Returns true if claimed, false if already claimed or not found
- Uses `(community_id, event_id, event_created_at)` as the lookup key
- Prevents duplicate processing on retry/crash recovery

### Claim with Delivery Stamp

```rust
async fn claim_due_reminder_with_stamp(
    &self,
    community_id: CommunityId,
    event_id: &[u8],
    event_created_at: DateTime<Utc>,
    delivery_stamp: i64,
) -> Result<bool>
```

**Semantics:**
- Like `claim_due_reminder` but also records a delivery timestamp
- `delivery_stamp` is an application-layer marker (e.g., delivery attempt #)
- Atomic: update succeeds or fails, no partial state

### Release Reminder

```rust
async fn release_due_reminder(
    &self,
    community_id: CommunityId,
    event_id: &[u8],
    event_created_at: DateTime<Utc>,
    delivery_stamp: i64,
) -> Result<bool>
```

**Semantics:**
- Clears the delivery claim so reminder can be retried
- Returns true if released, false if not found or different stamp
- Used when delivery fails and should be retried
- Requires matching `(community_id, event_id, event_created_at, delivery_stamp)`

## Concurrency & Atomicity

### What is Atomic?

- Single event insert
- Single event delete
- Reaction emoji deduplication
- Reminder claim/release

### What is NOT Atomic?

- Multi-event operations
- Cascading deletes
- Thread counter updates

**Design Note:** Applications must implement higher-level atomicity if needed (e.g., "insert event + increment reply_count"). The EventStore provides atomic building blocks; application logic composes them.

### Concurrent Writes

- Multiple threads can insert/query simultaneously
- Deduplication is handled correctly under concurrency
- Last-write-wins for replaceable events (by timestamp, then ID)
- No guaranteed isolation level (implementations may vary)

## Performance Expectations

### Expected Workload

- 100–1000 events/second ingestion
- 1000–10000 queries/second
- p50 latency: 1–5ms per operation
- p95 latency: 10–50ms per operation
- p99 latency: 50–200ms per operation

Actual numbers depend on:
- Cluster size and network latency
- Query complexity (filters, limit)
- Index coverage
- Storage backend (Postgres, FeltDB, etc.)

## Backward Compatibility

The EventStore contract is versioned. If Buzz introduces new operations or changes existing signatures, a new version of the trait will be introduced. Implementations must declare which versions they support.

For now, there is only **EventStore v1**.

## Migration Path

When migrating from Postgres to FeltDB:

1. Implement FeltDB adapter to EventStore trait
2. Run parity tests (same workload, both implementations)
3. Shadow mode: reads go to both, compare results
4. Cutover: make FeltDB primary, keep Postgres as fallback
5. Cleanup: remove Postgres code

This contract ensures FeltDB can serve as a drop-in replacement.
