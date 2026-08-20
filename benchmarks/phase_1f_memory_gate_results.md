# Phase 1f Memory Gate: Complete Results

## Status
**MEASUREMENT PASSED** (Accurate characterization)
**PRODUCTION GATE BLOCKED** (Resource viability unestablished)

---

## Raw Results

### 10K Dataset
```
Checkpoint                VmRSS       VmPeak      Delta      Finding
─────────────────────────────────────────────────────────────────────
Startup (empty)          3.60 MB     136.13 MB   baseline   
After load               87.93 MB    208.04 MB   +84.33 MB
After 5min idle          87.93 MB    208.04 MB   0.0%       NOT released
After queries            93.46 MB    208.04 MB   +5.53 MB   Query overhead

Per-Event: RSS 9.00 KB | DB 1.72 KB | Total 10.73 KB
Retention: 100% (persistent overhead)
Test Duration: 301 seconds
```

### 100K Dataset
```
Checkpoint                VmRSS       VmPeak      Delta      Finding
─────────────────────────────────────────────────────────────────────
Startup (empty)          3.54 MB     136.13 MB   baseline
After load               824.87 MB   902.40 MB   +821.33 MB
After 5min idle          824.87 MB   902.40 MB   0.0%       NOT released
After queries            846.62 MB   936.40 MB   +21.75 MB  Query overhead

Per-Event: RSS 8.45 KB | DB 1.73 KB | Total 10.17 KB
Retention: 100% (persistent overhead)
Test Duration: 312 seconds
```

### 1M Dataset
```
Checkpoint                VmRSS       VmPeak      Delta      Finding
─────────────────────────────────────────────────────────────────────
Startup (empty)          3.56 MB     136.13 MB   baseline
After load               8573.49 MB  8666.28 MB  +8569.93 MB
After 5min idle          8573.49 MB  8666.28 MB  0.0%       NOT released
After queries            8614.57 MB  9067.98 MB  +41.08 MB  Query overhead

Per-Event: RSS 8.78 KB | DB 1.73 KB | Total 10.51 KB
Retention: 100% (persistent overhead)
Test Duration: 462 seconds
```

---

## Critical Findings

### 1. Memory is 100% Persistent
- All three datasets retain identical RSS after 5-minute idle
- NOT query working set (would be released)
- NOT allocator fragmentation (would settle)
- **PERSISTENT overhead staying allocated indefinitely**

### 2. Scaling is Linear and Stable
```
Events     RSS (GB)    KB/event    DB (GB)     KB/event    Variance
────────────────────────────────────────────────────────────────────
10K        0.088       9.00        0.017       1.72        +3%
100K       0.825       8.45        0.169       1.73        -4%
1M         8.573       8.78        1.692       1.73        0%
────────────────────────────────────────────────────────────────────
Average per-event: 8.74 KB RSS ± 0.3 KB | 1.73 KB DB (stable)
```

**Linear scaling confirmed:** RSS ≈ C + 8.7 KB × events

### 3. Memory Amplification: ~5× Durable Storage
```
1M Events Breakdown:
├─ Durable DB file: 1.69 GB (1.73 KB/event)
├─ VmRSS overhead: 8.57 GB (8.78 KB/event)
└─ Unexplained RSS: 6.88 GB (6.88 KB/event unaccounted)

Ratio: 8.78 KB RAM / 1.73 KB durable = 5.08× expansion
```

This is the central mystery: **Where is the 6.88 GB?**

### 4. Implications for Scale
```
Projected Resource Usage (if linear):
Events      RSS         DB          Total       Feasible?
──────────────────────────────────────────────────────────
1M          8.6 GB      1.7 GB      10.3 GB     ✓ (fits)
10M         ~86 GB      ~17 GB      ~103 GB     ✗ (marginal)
100M        ~860 GB     ~170 GB     ~1030 GB    ✗ (unacceptable)
1B          ~8.6 TB     ~1.7 TB     ~10.3 TB    ✗ (prohibitive)
```

For relay-scale (potentially millions of events), current memory efficiency is a blocker.

---

## Classification: BLOCKED for Attribution

**Measurement Gate: PASS**
- ✅ Durable storage measured independently (1.73 KB/event)
- ✅ RSS measured independently (8.78 KB/event at 1M)
- ✅ Memory behavior understood: linear, persistent, deterministic
- ✅ No unbounded growth (clean linear scaling)
- ✅ Allocation behavior characterized (100% retention after idle)

**Production Resource Gate: BLOCKED**
- ❌ WHERE does 6.88 GB excess RSS go? (unknown attribution)
- ❌ Can memory be reduced while maintaining functionality?
- ❌ Is the overhead in FeltDB core or Buzz adapter?
- ❌ Can this scale be made acceptable (target: 2-3 KB/event)?

---

## Diagnosis Framework

Candidate classifications for the 6.88 GB excess RSS at 1M events:

| Category | Hypothesis | Impact | Fixability |
|----------|-----------|--------|-----------|
| **A** | Storage representation inefficient | Fundamental representation | Addressable |
| **B** | Query materialization holds large structures | Performance issue | Addressable |
| **C** | Cache/eviction policy not working | Tuning issue | Configurable |
| **D** | Buzz adapter retaining StoredEvent objects | Application-level | Quick fix |
| **E** | FeltDB core design creates unavoidable overhead | Architecture | Major redesign |

**Evidence to collect:**
- FeltDB alone vs FeltDB+Buzz (isolates D vs E)
- Scaling regression 1→1M (identifies fixed vs per-event)
- Payload sensitivity (isolates structure vs content)
- Component profiling (direct attribution to subsystems)

---

## Environment Snapshot

```
CPU:              Intel(R) Xeon(R) Processor @ 2.80GHz
RAM:              15.7 GB (total available)
OS/Kernel:        Linux 6.18.5-fc-v20
Rust:             rustc 1.95.0 (59807616e 2026-04-14)
Buzz Commit:      e2bfd9578244 (Phase 1f enhancement)
Build Profile:    release (optimized)
Filesystem:       Linux ext4
Available Disk:   ~100+ GB (sufficient)
```

---

## Next Phase: Phase 1f-M (Memory Attribution)

**BLOCKED until attribution complete:**
- ❌ Workload Gate (1h+ sustained mixed workload)
- ❌ Recovery Gate (crash/recovery durability)
- ❌ Scale Gate (10M test if 1M linear)
- ❌ Shadow Mode

**PROCEED with attribution:**
1. FeltDB isolation test (vs Buzz adapter)
2. Scaling regression (1-10-100-1K-10K-100K-1M)
3. Payload sensitivity (synthetic vs real events)
4. Component profiling (indexes, metadata, caching)

**Expected deliverables:**
- `memory-attribution.md` (narrative findings)
- `memory-attribution.json` (structured data)
- Recommendation: optimize/accept/escalate

**Timeline:** 6-12 hours of focused diagnostic work

---

## Key Insight

This is not a measurement problem. It is a diagnosis problem.

We've **accurately characterized** what doesn't work at scale.

We've **not yet identified** why.

The next phase is **investigative**, not experimental.

Before Shadow Mode: **understand the substrate.**
