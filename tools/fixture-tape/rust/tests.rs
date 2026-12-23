mod reader;

use reader::{RawValue, load_case};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const CASE: &str = "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay";
const CATALOG_HASH: &str = "91b686d87879415f561d98718fb18f0649188ba250733db33775838332772c0e";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn catalog() -> PathBuf {
    root().join("tools/fixture-tape/portable/product-suite/execution.json")
}
fn digest(path: &Path) -> String {
    Sha256::digest(std::fs::read(path).expect("read test input"))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn reviewed_original_case_decodes_real_typed_fixture_rows() {
    let loaded = load_case(&root(), &catalog(), CATALOG_HASH, CASE);
    assert!(loaded.is_ok(), "{loaded:?}");
    let inputs = loaded.expect("reviewed case");
    assert_eq!(inputs.case_id, CASE);
    assert_eq!(inputs.profile.app_timezone, "UTC");
    assert_eq!(inputs.profile.php_default_timezone, "UTC");
    assert_eq!(inputs.fixtures.len(), 2);
    assert_eq!(inputs.entropy.len(), 2);
    assert_eq!(
        inputs.fixtures[0].php_class,
        "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer"
    );
    assert_eq!(inputs.fixtures[0].public_key, RawValue::Integer("1".into()));
    assert!(
        inputs
            .verified_dependency_paths
            .iter()
            .any(|p| p.ends_with("capture/junit.xml"))
    );
}

#[test]
fn all_frozen_catalog_cases_decode_with_original_source_and_native_anchors() {
    let mut observed_cases = BTreeSet::new();
    let mut dependencies = BTreeSet::new();
    for entry in reader::REVIEWED_CATALOGS
        .iter()
        .chain(reader::CAPTURED_CATALOGS)
    {
        let path = root().join(entry.relative_path);
        assert_eq!(digest(&path), entry.sha256);
        let catalog: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for row in catalog["cases"].as_array().unwrap() {
            let case_id = row["case_id"].as_str().unwrap();
            assert_eq!(case_id.rsplit_once("::").unwrap().0, entry.php_test_class);
            let loaded = load_case(&root(), &path, entry.sha256, case_id)
                .expect("actual sealed case inputs");
            assert_eq!(loaded.case_id, case_id);
            assert!(
                observed_cases.insert(case_id.to_owned()),
                "duplicate input case {case_id}"
            );
            dependencies.extend(loaded.verified_dependency_paths);
        }
    }
    assert_eq!(observed_cases.len(), 232);
    let indexed_cases: BTreeSet<_> = reader::REVIEWED_CASES
        .iter()
        .chain(reader::CAPTURED_CASES)
        .map(|entry| {
            let inputs = load_case(
                &root(),
                &root().join(entry.catalog.relative_path),
                entry.catalog.sha256,
                entry.case_id,
            )
            .expect("explicit reviewed case binding");
            assert_eq!(inputs.case_id, entry.case_id);
            entry.case_id.to_owned()
        })
        .collect();
    assert_eq!(indexed_cases, observed_cases);
    let adopted: Vec<_> = reader::adopted_cases().collect();
    let adopted_ids: BTreeSet<_> = adopted
        .iter()
        .map(|entry| entry.case_id.to_owned())
        .collect();
    assert_eq!(adopted.len(), 232);
    assert_eq!(adopted_ids, observed_cases);

    dependencies.insert(
        root()
            .join("tools/fixture-tape/rust/reader.rs")
            .canonicalize()
            .unwrap(),
    );
    dependencies.insert(
        root()
            .join("tools/fixture-tape/rust/catalogs.rs")
            .canonicalize()
            .unwrap(),
    );
    if let Some(output) = std::env::var_os("JWALLET_FIXTURE_DEPENDENCY_OUTPUT") {
        let files: Vec<_> = dependencies
            .into_iter()
            .map(|path| {
                let relative = path
                    .strip_prefix(root())
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned();
                serde_json::json!({"path":relative,"sha256":digest(&path)})
            })
            .collect();
        let report = serde_json::json!({"schema":"jwallet-fixture-reader-dependencies-v1","case_count":observed_cases.len(),"files":files});
        std::fs::write(output, serde_json::to_vec_pretty(&report).unwrap())
            .expect("write explicitly requested dependency manifest");
    }
}

#[test]
fn changed_catalog_digest_is_rejected() {
    assert!(load_case(&root(), &catalog(), &"0".repeat(64), CASE).is_err());
}

fn copy_tree(source: &Path, destination: &Path) {
    std::fs::create_dir_all(destination).expect("create test fixture directory");
    for entry in std::fs::read_dir(source).expect("list test fixture directory") {
        let entry = entry.expect("test directory entry");
        let target = destination.join(entry.file_name());
        if entry.file_type().expect("test file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copy sealed test fixture");
        }
    }
}

struct CopiedCatalog {
    directory: PathBuf,
}
impl CopiedCatalog {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "jwallet-reader-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).expect("exclusive temporary test directory");
        copy_tree(
            &catalog().parent().expect("catalog parent").join("test_pay"),
            &directory.join("test_pay"),
        );
        std::fs::copy(catalog(), directory.join("execution.json")).expect("copy catalog");
        Self { directory }
    }
    fn catalog(&self) -> PathBuf {
        self.directory.join("execution.json")
    }
    fn edit_catalog(&self, edit: impl FnOnce(&mut Value)) {
        let path = self.catalog();
        let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        edit(&mut value);
        std::fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    }
    fn load(&self) -> Result<reader::CaseInputs, reader::ReaderError> {
        load_case(&root(), &self.catalog(), &digest(&self.catalog()), CASE)
    }
    fn reseal_tape(&self, edit: impl FnOnce(&mut Value)) {
        let path = self.directory.join("test_pay/capture.json");
        let mut tape: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        edit(&mut tape);
        let bytes = serde_json::to_vec(&tape).unwrap();
        for name in [
            "capture.json",
            "replay.json",
            "capture/tape.json",
            "replay/tape.json",
        ] {
            std::fs::write(self.directory.join("test_pay").join(name), &bytes).unwrap();
        }
        let tape_hash = digest(&path);
        let evidence_path = self.directory.join("test_pay/execution.json");
        let mut evidence: Value =
            serde_json::from_slice(&std::fs::read(&evidence_path).unwrap()).unwrap();
        for stage in ["capture", "replay"] {
            evidence[stage]["tape_sha256"] = tape_hash.clone().into();
        }
        std::fs::write(&evidence_path, serde_json::to_vec(&evidence).unwrap()).unwrap();
        self.edit_catalog(|catalog| {
            let row = catalog["cases"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|row| row["case_id"] == CASE)
                .unwrap();
            row["input_tape_sha256"] = tape_hash.into();
            row["evidence_sha256"] = digest(&evidence_path).into();
        });
    }
}
impl Drop for CopiedCatalog {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn changed_selected_tape_is_rejected_without_touching_rust_source() {
    let input = CopiedCatalog::new();
    std::fs::write(input.directory.join("test_pay/capture.json"), b"{}").unwrap();
    assert!(input.load().is_err());
}

#[test]
fn changed_sealed_instrumentation_is_rejected() {
    let input = CopiedCatalog::new();
    std::fs::write(
        input.directory.join("test_pay/instrumentation-source.php"),
        b"<?php /* changed */",
    )
    .unwrap();
    assert!(input.load().is_err());
}

#[test]
fn duplicate_case_ids_in_an_otherwise_resealed_catalog_are_rejected() {
    let input = CopiedCatalog::new();
    input.edit_catalog(|value| {
        let cases = value["cases"].as_array_mut().unwrap();
        cases.push(cases[0].clone());
    });
    assert!(input.load().is_err());
}

#[test]
fn a_foreign_case_id_cannot_replace_an_original_case() {
    let input = CopiedCatalog::new();
    input.edit_catalog(|value| {
        value["cases"][0]["case_id"] = "Foreign::case".into();
    });
    assert!(input.load().is_err());
}

#[test]
fn tape_paths_cannot_escape_the_catalog_directory() {
    let input = CopiedCatalog::new();
    input.edit_catalog(|value| {
        let case = value["cases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["case_id"] == CASE)
            .unwrap();
        case["input_tape_path"] = "../outside/capture.json".into();
    });
    let error = input.load().expect_err("unsafe input path");
    assert!(error.to_string().contains("path"), "{error}");
}

#[test]
fn unknown_raw_type_is_rejected_after_all_container_hashes_are_updated() {
    let input = CopiedCatalog::new();
    input.reseal_tape(|tape| {
        tape["fixtures"][0]["public_key"]["type"] = "coerced_integer".into();
    });
    assert!(
        input
            .load()
            .expect_err("unknown tag")
            .to_string()
            .contains("unsupported raw fixture type")
    );
}

#[test]
fn duplicate_raw_attributes_are_rejected_after_resealing() {
    let input = CopiedCatalog::new();
    input.reseal_tape(|tape| {
        let row = tape["fixtures"][0]["stored_row"].as_array_mut().unwrap();
        row.push(row[0].clone());
    });
    assert!(
        input
            .load()
            .expect_err("duplicate attribute")
            .to_string()
            .contains("duplicate fixture attribute")
    );
}

#[test]
fn noncanonical_integer_is_rejected_after_resealing() {
    let input = CopiedCatalog::new();
    input.reseal_tape(|tape| {
        tape["fixtures"][0]["public_key"]["value"] = "01".into();
    });
    assert!(
        input
            .load()
            .expect_err("integer spelling")
            .to_string()
            .contains("canonical fixture integer")
    );
}

#[test]
fn out_of_range_entropy_is_rejected_after_resealing() {
    let input = CopiedCatalog::new();
    input.reseal_tape(|tape| {
        tape["entropy"][0]["value"] = 101.into();
    });
    assert!(
        input
            .load()
            .expect_err("entropy range")
            .to_string()
            .contains("entropy outside declared bounds")
    );
}
