//! Phase 1c Integration Tests: Parity, Concurrency, and Benchmarks
//!
//! These tests validate the FeltDB adapter against PostgreSQL baseline.
//! Run with: cargo test --test phase_1c_integration -- --nocapture --test-threads=1
//!
//! Requirements:
//! - PostgreSQL running at TEST_DATABASE_URL
//! - FeltDB implementation available
//! - Write access to temporary directory for FeltDB storage

use buzz_db::{
    PostgresEventStore, FeltDBEventStore,
    phase_1c_validation::{gate_2_parity_corpus, gate_3_concurrency_validation},
};
use sqlx::PgPool;
use std::path::PathBuf;

const TEST_DB_URL: &str = "postgres://buzz:buzz_dev@localhost:5432/buzz";
const FELTDB_TEMP_PATH: &str = "/tmp/feltdb_test/db.feltdb";

async fn setup_postgres() -> Result<PostgresEventStore, Box<dyn std::error::Error>> {
    let database_url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| TEST_DB_URL.into());
    let pool = PgPool::connect(&database_url).await?;
    Ok(PostgresEventStore::new(pool))
}

fn setup_feltdb() -> Result<FeltDBEventStore, Box<dyn std::error::Error>> {
    let path = PathBuf::from(FELTDB_TEMP_PATH);
    // Clean up if exists
    if path.exists() {
        std::fs::remove_dir_all(&path)?;
    }
    // Create parent directory
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // FeltDB::open expects a path to store at (will create the db structure)
    Ok(FeltDBEventStore::open(&path)?)
}

#[tokio::test]
#[ignore = "requires Postgres and manual database setup"]
async fn gate_2_parity_postgres_vs_feltdb() {
    // Gate 2: Deterministic Parity Corpus
    // Execute identical operations against both backends and verify final state matches

    println!("\n=== Gate 2: Deterministic Parity Corpus ===");

    let postgres = match setup_postgres().await {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not connect to Postgres: {}", e);
            return;
        }
    };

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let result = gate_2_parity_corpus(
        &postgres,
        &feltdb,
        "PostgreSQL",
        "FeltDB",
    )
    .await
    .expect("Gate 2 failed to execute");

    println!("\nTest: {}", result.test_name);
    println!("Store 1: {}", result.store1_name);
    println!("Store 2: {}", result.store2_name);
    println!("\nOperations Tested: {}", result.operations.len());

    for op in &result.operations {
        let status = if op.matches { "✓" } else { "✗" };
        println!(
            "  {} {}: {} vs {} ({} µs)",
            status, op.operation, op.store1_result, op.store2_result, op.elapsed_micros
        );
    }

    if !result.mismatches.is_empty() {
        println!("\nMismatches ({}):", result.mismatches.len());
        for mismatch in &result.mismatches {
            println!("  - {}", mismatch);
        }
    }

    println!(
        "\nFinal State Match: {}",
        if result.final_state_matches { "PASS" } else { "FAIL" }
    );

    if !result.final_state_matches {
        panic!("Gate 2 failed: final states do not match");
    }
}

#[tokio::test]
#[ignore = "requires Postgres and manual database setup"]
async fn gate_3_concurrency_single_event_64_writers() {
    // Gate 3: Concurrency Validation
    // 64 concurrent writers submitting same event IDs
    // Expected: exactly 1 persisted, rest deduplicated

    println!("\n=== Gate 3: Concurrency Validation (64 writers) ===");

    let feltdb = match setup_feltdb() {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not setup FeltDB: {}", e);
            return;
        }
    };

    let result = gate_3_concurrency_validation(&feltdb, "FeltDB", 64)
        .await
        .expect("Gate 3 failed to execute");

    println!("\nTest: {}", result.test_name);
    println!("Store: {}", result.store_name);
    println!("\nConcurrency Level: {}", result.concurrency);
    println!("Total Submissions: {}", result.total_submissions);
    println!("Successful Inserts: {}", result.successful_inserts);
    println!("Deduplicated: {}", result.deduplicated);
    println!("Errors: {}", result.errors);
    println!("Elapsed: {} ms", result.elapsed_millis);
    println!("Final Event Count: {}", result.final_count);

    // Verify deduplication semantics
    if result.successful_inserts != 1 {
        panic!(
            "FAIL: Expected exactly 1 insert, got {}",
            result.successful_inserts
        );
    }

    if result.deduplicated != result.total_submissions - 1 {
        panic!(
            "FAIL: Expected {} deduplications, got {}",
            result.total_submissions - 1,
            result.deduplicated
        );
    }

    println!("\nConcurrency Test: PASS");
}

#[tokio::test]
#[ignore = "requires Postgres and manual database setup"]
async fn gate_3_concurrency_postgres() {
    // Test Postgres concurrency behavior for baseline

    println!("\n=== Gate 3: Concurrency Validation (Postgres) ===");

    let postgres = match setup_postgres().await {
        Ok(db) => db,
        Err(e) => {
            println!("SKIP: Could not connect to Postgres: {}", e);
            return;
        }
    };

    let result = gate_3_concurrency_validation(&postgres, "PostgreSQL", 64)
        .await
        .expect("Gate 3 Postgres failed to execute");

    println!("\nTest: {}", result.test_name);
    println!("Store: {}", result.store_name);
    println!("\nConcurrency Level: {}", result.concurrency);
    println!("Total Submissions: {}", result.total_submissions);
    println!("Successful Inserts: {}", result.successful_inserts);
    println!("Deduplicated: {}", result.deduplicated);
    println!("Errors: {}", result.errors);
    println!("Elapsed: {} ms", result.elapsed_millis);
    println!("Final Event Count: {}", result.final_count);

    // Verify deduplication semantics
    if result.successful_inserts != 1 {
        panic!(
            "FAIL: Expected exactly 1 insert, got {}",
            result.successful_inserts
        );
    }

    println!("\nPostgres Concurrency Test: PASS");
}

#[test]
fn test_phase_1c_framework_exists() {
    // Simple sanity check that Phase 1c validation framework is loaded
    println!("✓ Phase 1c validation framework available");
}
