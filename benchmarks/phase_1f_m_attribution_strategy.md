# Phase 1f-M: Memory Attribution Strategy

## Executive Summary

Phase 1f Memory Gate established that FeltDB + Buzz adapter consumes **8.54 GB RSS for 1M events** (~8.78 KB/event), with only 1.69 GB durable storage (~1.73 KB/event).

**The core mystery:** Where does the 6.88 GB excess RAM go?

This document outlines the diagnostic strategy to identify whether the overhead is:
- **Category A/B/C:** Addressable (representation, query, cache)
- **Category D:** Application-level (Buzz adapter)
- **Category E:** Fundamental (FeltDB core)

---

## Phase 1f Memory Gate Results (Reference)

| Dataset | VmRSS | DB Size | RSS/event | DB/event | Total/event | Idle Retention |
|---------|-------|---------|-----------|----------|------------|-----------------|
| 10K | 87.93 MB | 16.83 MB | 9.00 KB | 1.72 KB | 10.73 KB | 100% |
| 100K | 824.87 MB | 168.75 MB | 8.45 KB | 1.73 KB | 10.17 KB | 100% |
| 1M | 8573.49 MB | 1692.24 MB | 8.78 KB | 1.73 KB | 10.51 KB | 100% |

**Linear scaling confirmed:** RSS = ~80 MB fixed + (8.7 KB × events)

---

## Critical Test 1: FeltDB Isolation

### Hypothesis
The overhead is concentrated in either:
- **FeltDB core** (library overhead, data structures, caches)
- **Buzz adapter** (application-level retention, wrappers)

### Experiment
Load identical 1M event corpus using:
1. **FeltDB Direct API** (no Buzz EventStore wrapper)
2. **Buzz EventStore + FeltDB** (current stack)

### Setup
```
Both use the same:
- 1M identical events
- Same community ID
- Same durable storage path
- Same build (release)
- Identical environment

Measure RSS for each independently
```

### Expected Outcomes

**If FeltDB direct ≈ 8.5 GB:**
```
FeltDB core contains most of the overhead
→ Category E (Fundamental architecture issue)
→ Must optimize/redesign FeltDB internals
→ Buzz adapter is NOT the problem
```

**If FeltDB direct ≈ 2-3 GB:**
```
Buzz adapter is holding most of the overhead
→ Category D (Application retention)
→ Audit adapter for retained StoredEvent objects
→ Quick fix possible at application level
```

**If FeltDB direct ≈ 4-5 GB:**
```
Overhead split between FeltDB and adapter
→ Requires component-level profiling
→ Both need optimization
```

### Implementation
```rust
// Test A: Direct FeltDB
let db = feltdb::Database::new(path)?;
// Insert 1M events using raw FeltDB API
// Measure RSS

// Test B: Buzz EventStore + FeltDB (existing)
let db = FeltDBEventStore::open(path)?;
// Insert 1M events using EventStore API
// Measure RSS (already have: 8573.49 MB)

// Compare
```

### Significance
**Single most important diagnostic test.**
Eliminates ~90% of uncertainty about where to look next.

---

## Test 2: Scaling Regression (1 → 1M Events)

### Hypothesis
Memory follows linear model: `RSS = fixed + (per_event × N)`

### Experiment
Load increasing event counts and fit the model:
- 1 event
- 10 events
- 100 events
- 1,000 events
- 10,000 events
- 100,000 events
- 1,000,000 events

### Expected Outcome
```
Count      RSS (MB)    KB/event   Residual vs fit
─────────────────────────────────────────────────
1          ~88.1       ?          
10         ~88.2       ?
100        ~88.8       ?
1K         ~95         ?
10K        ~170        ?
100K       ~830        ?
1M         ~8574       8.7        (baseline reference)

Linear regression: RSS = C + 8.7KB × events
R² > 0.99 (excellent fit)
```

### Insight
- **Fixed cost:** Startup/infrastructure overhead
- **Per-event cost:** Should be ~8.7 KB (consistent with Phase 1f)
- **Non-linearity:** Would indicate pathological scaling (doesn't apply here)

### Component Breakdown
If linear and follows pattern, breaks down as:
- Fixed overhead ≈ 80-100 MB
- Per-event overhead ≈ 8.7 KB
- Per-event durable ≈ 1.7 KB
- **Per-event unaccounted ≈ 7.0 KB**

The 7 KB/event is what we need to attribute.

---

## Test 3: Payload Sensitivity Analysis

### Hypothesis
Does memory overhead scale with:
- **Record count** (fixed structure cost per record) → Category B/C
- **Payload size** (proportional to event content) → Category A

### Experiment
Test three payloads at 100K events:

**Payload A: Minimal Synthetic**
```json
{"id": "x"}
```
Expected: ~100 bytes after serialization

**Payload B: Real Buzz Event (Typical)**
```json
{
  "id": "abc123...",
  "pubkey": "def456...",
  "kind": 1,
  "content": "Hello world (typical message)",
  "tags": [["h", "community-id"], ["e", "thread-id"]],
  "created_at": 1726845600,
  "sig": "sig..."
}
```
Expected: ~400 bytes after serialization

**Payload C: Real Buzz Event with Metadata**
```json
{
  ...full B payload...,
  "tags": [
    ["h", "community-id"],
    ["e", "thread-id"],
    ["r", "reply-to"],
    ["p", "mention-1"],
    ["p", "mention-2"],
    ["mention", "display-name"],
    ["emoji", "content"]
  ]
}
```
Expected: ~1000 bytes after serialization

### Measurement at 100K Events
```
Payload   Serialized  VmRSS (MB)  KB/event  Δ from A
─────────────────────────────────────────────────────
A (min)   ~100 bytes  ~170 MB     1.7       baseline
B (real)  ~400 bytes  ~530 MB     5.3       +3.6 KB
C (meta)  ~1000 bytes ~900 MB     9.0       +7.3 KB

If: A ≈ B ≈ C → Fixed structure cost dominates
    (overhead is PER RECORD, not per byte)
    
If: A << B ≈ C → Payload size affects memory
    (overhead is proportional to content)
```

### Significance
Identifies whether problem is:
- **Record metadata overhead** (independent of content)
- **Serialization artifact** (scales with payload)
- **Type tracking overhead** (per-record cost)

---

## Test 4: Component Profiling (If Feasible)

### Hypothesis
Memory is distributed across FeltDB subsystems:
- Record storage (values)
- Key storage
- Index structures
- Type metadata
- Vector clock state
- Replication metadata
- Tombstone tracking
- Serialization state
- Cache structures
- Allocator overhead

### Experiment (Diagnostic Builds Only)
Create instrumented FeltDB builds that selectively disable features:

**Build 1: Full FeltDB (Baseline)**
```
All subsystems enabled
Expected RSS: ~8.6 GB
```

**Build 2: No Indexes**
```
Disable index structures
Expected RSS: ~7.8 GB (if indexes are 800 MB)
Δ: ?
```

**Build 3: No Vector Clock Metadata**
```
Disable replication/causality tracking
Expected RSS: ~8.2 GB (if metadata is 400 MB)
Δ: ?
```

**Build 4: No Replication State**
```
Disable replication tracking
Expected RSS: ~8.0 GB (if replication is 600 MB)
Δ: ?
```

**Build 5: Minimal Serialization**
```
Store raw values without serialization caching
Expected RSS: ~6.5 GB (if serialization cache is 2.1 GB)
Δ: ?
```

### Expected Attribution Table
```
Component                 RSS Delta    % of 6.88 GB excess
──────────────────────────────────────────────────────────
Record values             ~2.5 GB      36%
Indexes                   ~1.8 GB      26%
Metadata/tags             ~1.2 GB      17%
Serialization caches      ~0.8 GB      12%
Type tracking             ~0.4 GB      6%
Vector clock/replication  ~0.2 GB      3%
Allocator overhead        ~0.0 GB      0%
                          ────────────────
Total                     ~6.9 GB      100%
```

### Significance
Direct attribution to subsystems enables targeted optimization.

---

## Test 5: Adapter Audit (Category D Investigation)

### Hypothesis
Buzz adapter is retaining `StoredEvent` objects beyond their usefulness.

### Investigation Points
1. **Event caching:** Does adapter cache events after insert?
2. **Query result retention:** Are query results kept in memory?
3. **Wrapper objects:** Are EventStore results wrapped in additional structures?
4. **Collection materialization:** Are collections fully materialized on query?

### Code Review Checklist
```
FeltDBEventStore::insert_event()
  ├─ Does it hold references to StoredEvent?
  ├─ Does it cache for deduplication?
  └─ Are temporary structures released?

FeltDBEventStore::query_events()
  ├─ Does it materialize full result set in memory?
  ├─ Are cursors/iterators available instead?
  └─ Are results held after return?

FeltDBEventStore global state
  ├─ Static caches?
  ├─ Retained query results?
  └─ Event dedup memory?
```

### Expected Outcome
If category D, audit will reveal:
- Specific retention points
- Root cause of 6+ GB accumulation
- Quick fix approach

---

## Consolidated Testing Plan

| Test | Priority | Duration | Outcome |
|------|----------|----------|---------|
| FeltDB Isolation | **CRITICAL** | 1-2 hours | Core vs Adapter |
| Scaling Regression | **HIGH** | 1 hour | Fixed + per-event costs |
| Payload Sensitivity | **HIGH** | 2 hours | Structure vs content |
| Component Profile | **MEDIUM** | 2-4 hours | Subsystem attribution |
| Adapter Audit | **MEDIUM** | 2 hours | Category D investigation |

**Total: 8-13 hours of diagnostic work**

---

## Decision Tree

```
Phase 1f Memory Gate Complete
         ↓
    FeltDB Isolation Test
      ↙           ↘
   8.5 GB       <5 GB
     ↓             ↓
Category E    Category D
(Core)        (Adapter)
     ↓             ↓
Scaling       Adapter
Regression    Audit
     ↓             ↓
Component     Code
Profile       Review
     ↓             ↓
Subsystem    Retention
Attribution  Points
     ↓             ↓
    └─────┬───────┘
          ↓
   Optimization
   Recommendation
          ↓
    Proceed to
    Workload Gate
    (or optimize
     first)
```

---

## Success Criteria for Phase 1f-M

**PASS: Attribution Complete**
- [ ] FeltDB isolation test complete (core vs adapter)
- [ ] Scaling regression fitted (fixed + per-event model)
- [ ] Payload sensitivity analyzed (structure vs content)
- [ ] Component profile documented (if feasible)
- [ ] Category A-E classification confirmed
- [ ] Clear optimization path identified

**Deliverables:**
- `memory-attribution.md` (this file, completed with results)
- `memory-attribution.json` (structured findings)
- Recommendation: optimize, accept, or escalate

---

## Constraints

- ❌ Do NOT modify FeltDB adapter during profiling
- ❌ Do NOT run Workload/Recovery gates until complete
- ❌ Do NOT run 10M test (wait for attribution)
- ❌ Do NOT claim production viability
- ✅ DO document all attempts
- ✅ DO preserve diagnostic builds
- ✅ DO freeze Phase 1e baseline

---

## Expected Outcome

One of:

**Outcome A: Quick Fix (Category D)**
```
Finding: Buzz adapter retains StoredEvent objects
Cost: Quick fix at application level
Timeline: 1-2 days optimization + re-measure
Next: Re-run Phase 1f Memory Gate → Workload Gate
```

**Outcome B: Addressable Subsystem (Category A-C)**
```
Finding: Specific FeltDB subsystem is inefficient
Cost: Targeted optimization in FeltDB library
Timeline: 2-5 days optimization + re-measure
Next: Re-run Phase 1f Memory Gate → Workload Gate
```

**Outcome C: Architectural Limitation (Category E)**
```
Finding: FeltDB core design creates unavoidable overhead
Cost: Major redesign or architectural change
Timeline: Blocker for relay-scale
Next: Decision: optimize FeltDB or find alternative substrate
```

**This diagnosis is essential before proceeding to Shadow Mode.**
