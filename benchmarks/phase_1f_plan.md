# Phase 1f: Memory + Soak + Recovery Audit

## Status
**PLANNING** - Awaiting execution after Phase 1e baseline is frozen.

## Objective
Investigate the 8.38 GB RSS at 1M events and validate production viability before Shadow Mode.

Do NOT modify the adapter during this phase. Treat Phase 1e results as immutable baseline.

---

## Explicit Acceptance Criteria

### MEMORY GATE
- [ ] Durable database file size measured at 10K/100K/1M
- [ ] RSS measured independently from durable size
- [ ] Memory attribution identified (FeltDB core, serialization, indexes, caches, etc.)
- [ ] No unbounded cache or retained working set discovered
- [ ] 1M-event memory behavior is understood and explained

### WORKLOAD GATE
- [ ] Sustained mixed workload executed for minimum 1 hour (70% read / 20% insert / 5% dupe / 3% delete / 2% NIP-33)
- [ ] RSS trajectory recorded at 15-minute intervals
- [ ] Throughput trajectory recorded at 15-minute intervals
- [ ] p50/p95/p99 latency trajectory recorded at 15-minute intervals
- [ ] No throughput degradation observed
- [ ] No memory leak observed

### RECOVERY GATE
- [ ] Process killed during active writes (not quiescent shutdown)
- [ ] Database restart initiated
- [ ] Recovery completes successfully
- [ ] No data corruption detected
- [ ] No accepted events lost (durability guarantee verified)
- [ ] EventStore parity confirmed post-recovery (query all events, verify count and signatures)

### SCALE GATE
- [ ] 1M event database remains stable with linear behavior confirmed
- [ ] 10M event test executed if 1M memory remains linear (to validate projection)
- [ ] If 10M reaches unacceptable levels, investigation stops and findings are reported

---

## Critical Durability Invariant

For recovery testing, maintain three separate counts:

```
accepted_before_crash ≥ durable_after_recovery
```

**Definitions:**
- **accepted**: Operations client considers successful before crash (returns success to caller)
- **durable**: Events actually persisted to stable storage before crash (verify via checkpoint inspection)
- **recovered**: Events present and queryable after restart

**Invariant:** Recovered count must equal durable count (not accepted count).

This prevents accidentally counting speculative/uncommitted operations as successfully persisted.

---

## Detailed Measurements

### 1. Memory Breakdown at Scale

For 10K, 100K, 1M (and 10M if warranted):

```
Checkpoint                Memory (MB)   Notes
──────────────────────────────────────────────
Startup (empty)           
After load (no queries)   
After load + 60s idle     (allocator settling)
After query workload      (predicate stress)
After mixed workload 1h   (sustained)
After restart/recovery    (durable state only)
```

Measure using:
- `/proc/self/status` (VmRSS, VmPeak)
- `pmap` for granular breakdown
- Rust allocator introspection if available

### 2. Durable Storage vs RSS

```
Dataset   Events     DB Size   RSS      RSS/Event   DB/Event   Total/Event
────────────────────────────────────────────────────────────────────────────
10K       10,000     ??? MB    84 MB    8.4 KB      ??? KB     ??? KB
100K      100,000    ??? MB    826 MB   8.2 KB      ??? KB     ??? KB
1M        1,000,000  ??? MB    8576 MB  8.6 KB      ??? KB     ??? KB
10M       10,000,000 ??? MB    ??? GB   ??? KB      ??? KB     ??? KB
```

### 3. Read Workload Breakdown at 1M

For each operation, run 1000 iterations and record:

| Operation Type | Ops/sec | p50 ms | p95 ms | p99 ms | RSS Δ MB |
|---|---|---|---|---|---|
| Direct ID lookup | | | | | |
| exists check | | | | | |
| Query all (community) | | | | | |
| Query by author | | | | | |
| Query by kind | | | | | |
| Query by time range | | | | | |
| Query community + kind | | | | | |
| Query community + time | | | | | |
| Mixed filter (3+ predicates) | | | | | |
| Count operation | | | | | |
| Pagination (offset=50000, limit=1000) | | | | | |

### 4. Sustained Mixed Workload (1+ hour)

**Workload composition:**
- 70% reads (evenly distributed: 10% each of 7 operation types above)
- 20% inserts (random content, distributed across communities)
- 5% duplicate inserts (same event, concurrent writers)
- 3% soft deletes (random existing events)
- 2% NIP-33 replacements (new events with same d-tag)

**Metrics recorded every 15 minutes:**
- RSS (MB)
- CPU (%)
- Throughput (ops/sec)
- Insert rate (events/sec)
- Query rate (queries/sec)
- p50 latency (ms)
- p95 latency (ms)
- p99 latency (ms)
- Error count
- Event count (verify no data loss)

**Success criteria:**
- Memory: No unbounded growth (linear or plateauing is acceptable, exponential is not)
- Throughput: Stable or improving (not degrading)
- Latency: No significant increase (p99 should not degrade)
- Errors: Zero

### 5. Crash/Recovery at 1M

**Setup:**
- Load 1M stable event database
- Start mixed workload (same as #4)
- After 5 minutes of active writes, force kill the process

**Recovery phase:**
- Restart FeltDB adapter
- Measure:
  - Startup time (cold)
  - Recovery time (until queryable)
  - RSS after recovery
  - First query latency

**Verification:**
- Query all events
- Compare event count to expected (1M + inserted during workload)
- Verify all event signatures are intact
- Check for tombstones or inconsistencies
- Verify community isolation maintained

**Success criteria:**
- Recovery completes without corruption
- No accepted events are lost
- All post-recovery queries return correct state
- State matches pre-kill snapshot + committed workload

---

## Investigation Framework

### If memory is 8.8 KB/event at 1M:

**Classify the problem:**

**A. Storage representation overhead**
- FeltDB is storing events inefficiently
- Solution: Optimize the stored representation
- Impact: Fundamental but addressable

**B. Query implementation overhead**
- Queries materialize large collections
- Solution: Implement indexed access patterns
- Impact: Affects predicate query performance

**C. Cache/working-set behavior**
- In-memory caches not evicting properly
- Solution: Tune cache size/eviction policy
- Impact: Configurable, not architectural

**D. Adapter behavior**
- Buzz adapter is accidentally retaining StoredEvent objects
- Solution: Fix the adapter
- Impact: Quick win if true

**E. Fundamental architecture**
- FeltDB's core design creates unavoidable overhead for this workload
- Solution: Consider storage model changes
- Impact: High-level decision point

### If memory is explained (e.g., "80% is query working set"):
- Problem: Not a blocker
- Action: Tune parameters and proceed to Shadow Mode with monitoring

### If memory stabilizes or is proportional to active working set:
- Problem: Expected behavior, not blocker
- Action: Proceed to Shadow Mode

### If memory grows without bound:
- Problem: Critical blocker
- Action: Pause Shadow Mode, investigate root cause

---

## 10M Scale Test (Conditional)

**Execute only if 1M results show linear memory growth.**

If truly linear (8.8 KB/event):
- 10M events → ~88 GB RSS

This could be a fundamental blocker for relay-scale.

**Measure:**
- Can the system handle 10M within feasible hardware?
- Does performance remain consistent?
- Does recovery time scale linearly?

**Decision point:**
- If 10M is unworkable: Classify as architectural limitation, document findings, pause production evaluation
- If 10M is feasible: Strong evidence of viable scaling, proceed to Shadow Mode with confidence

---

## Permanent Artifacts

### Versioned Baseline
```
benchmarks/buzz/
  phase-1e-baseline.md        (human-readable summary)
  phase-1e-results.json       (machine-readable)
  phase-1e-config.toml        (test configuration)
```

### Phase 1f Results
```
benchmarks/buzz/
  phase-1f-memory-breakdown.json
  phase-1f-workload-trajectory.csv
  phase-1f-recovery-log.txt
  phase-1f-10m-results.json (if executed)
```

### Before/After
All measurements must reference Phase 1e baseline for comparison.
If optimization is needed, document improvement as:
```
Metric          Phase 1E    Phase 1F-Optimized    Improvement
─────────────────────────────────────────────────────────────
1M RSS          8.38 GB     X.XX GB              Y% reduction
Throughput      8365 e/s    Z events/sec         +/- % change
```

---

## Gate Outcome

**PASS Phase 1f:**
- Memory explained and acceptable
- Workload stable for 1+ hour
- Recovery successful and verified
- → Proceed to Shadow Mode with PostgreSQL authoritative

**PASS Phase 1f (with optimization needed):**
- Memory identified but optimizable
- Workload stable
- Recovery verified
- → Optimize, re-measure, then Shadow Mode

**FAIL Phase 1f:**
- Unbounded memory growth
- Workload degradation
- Recovery corruption
- → Pause Shadow Mode, investigate root cause, iterate

---

## No Adapter Modifications During Phase 1f

Phase 1e results are frozen. Do not change:
- FeltDB adapter code
- Query implementations
- Caching behavior
- Serialization format

Phase 1f is diagnostic. Once we understand the memory, Phase 1g (if needed) will be optimization.

Premature optimization before understanding the problem invalidates the baseline.

---

## Timeline Estimate

- Memory breakdown: 2-4 hours
- Read workload benchmark: 2-3 hours
- Sustained 1h workload: 1-2 hours (+ data collection)
- Recovery testing: 1-2 hours
- Analysis & documentation: 2-3 hours
- 10M test (if needed): 3-5 hours

**Total: 11-19 hours of test execution + analysis**

Schedule as continuous runs, not fragmented.
