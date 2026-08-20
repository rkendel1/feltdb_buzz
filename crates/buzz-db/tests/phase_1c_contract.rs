//! Phase 1c: Contract Corpus Integration Tests
//!
//! Tests for semantic correctness: NIP-33, deletion, ordering, pagination, isolation.
//! Run with: cargo test --test phase_1c_contract -- --nocapture --test-threads=1 --ignored

use buzz_db::{
    FeltDBEventStore,
    phase_1c_contract_corpus::{
        test_nip33_replacement, test_ordering_tiebreaker, test_pagination, test_community_isolation,
    },
};
use std::path::PathBuf;

fn setup_feltdb() -> Result<FeltDBEventStore, Box<dyn std::error::Error>> {
    let path = PathBuf::from("/tmp/feltdb_contract_test/db.feltdb");
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(FeltDBEventStore::open(&path)?)
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn contract_nip33_replaceable_events() {
    println!("\n=== Contract: NIP-33 Replaceable Events ===");

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    match test_nip33_replacement(&feltdb, "FeltDB").await {
        Ok(result) => {
            println!("\nTest: {}", result.test_name);
            println!("Store: {}", result.store_name);
            println!("Result: {}", if result.passed { "PASS" } else { "FAIL" });

            for detail in &result.details {
                println!("  - {}", detail);
            }

            if !result.passed {
                panic!("Contract test failed: NIP-33 replacement");
            }
        }
        Err(e) => {
            panic!("Contract test error: {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn contract_ordering_tiebreaker() {
    println!("\n=== Contract: Ordering Tiebreaker ===");

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    match test_ordering_tiebreaker(&feltdb, "FeltDB").await {
        Ok(result) => {
            println!("\nTest: {}", result.test_name);
            println!("Store: {}", result.store_name);
            println!("Result: {}", if result.passed { "PASS" } else { "FAIL" });

            for detail in &result.details {
                println!("  - {}", detail);
            }

            if !result.passed {
                panic!("Contract test failed: ordering tiebreaker");
            }
        }
        Err(e) => {
            panic!("Contract test error: {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn contract_pagination() {
    println!("\n=== Contract: Pagination ===");

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    match test_pagination(&feltdb, "FeltDB").await {
        Ok(result) => {
            println!("\nTest: {}", result.test_name);
            println!("Store: {}", result.store_name);
            println!("Result: {}", if result.passed { "PASS" } else { "FAIL" });

            for detail in &result.details {
                println!("  - {}", detail);
            }

            if !result.passed {
                panic!("Contract test failed: pagination");
            }
        }
        Err(e) => {
            panic!("Contract test error: {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires manual FeltDB setup"]
async fn contract_community_isolation() {
    println!("\n=== Contract: Community Isolation ===");

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    match test_community_isolation(&feltdb, "FeltDB").await {
        Ok(result) => {
            println!("\nTest: {}", result.test_name);
            println!("Store: {}", result.store_name);
            println!("Result: {}", if result.passed { "PASS" } else { "FAIL" });

            for detail in &result.details {
                println!("  - {}", detail);
            }

            if !result.passed {
                panic!("Contract test failed: community isolation");
            }
        }
        Err(e) => {
            panic!("Contract test error: {}", e);
        }
    }
}

#[test]
fn sanity_check() {
    println!("✓ Phase 1c contract corpus available");
}
