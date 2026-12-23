//! Read reviewed PHP fixture inputs; no wallet observations or native inserts.
#[path = "catalogs.rs"]
mod catalogs;
#[allow(unused_imports)]
pub use catalogs::{
    CAPTURED_CASES, CAPTURED_CATALOGS, REVIEWED_CASES, REVIEWED_CATALOGS, adopted_cases,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawValue {
    Null,
    Bool(bool),
    Integer(String),
    Text(String),
    Float64Bits(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawAttribute {
    pub name: String,
    pub value: RawValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureEntry {
    pub php_class: String,
    pub logical_table: String,
    pub key_name: String,
    pub date_format: String,
    pub generated_attributes: Vec<String>,
    pub creating_attributes: Vec<RawAttribute>,
    pub created_attributes: Vec<RawAttribute>,
    pub public_key: RawValue,
    pub stored_row: Vec<RawAttribute>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntropyEntry {
    pub channel: String,
    pub minimum: i64,
    pub maximum: i64,
    pub value: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputProfile {
    pub app_timezone: String,
    pub php_default_timezone: String,
    pub php_version: String,
    pub php_int_size: u64,
    pub precision: String,
    pub serialize_precision: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseInputs {
    pub case_id: String,
    pub profile: InputProfile,
    pub fixtures: Vec<FixtureEntry>,
    pub entropy: Vec<EntropyEntry>,
    pub verified_dependency_paths: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct ReaderError(pub String);

impl std::fmt::Display for ReaderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Fixture input: {}", self.0)
    }
}
impl std::error::Error for ReaderError {}

pub fn load_case(
    workspace_root: &Path,
    catalog_path: &Path,
    expected_catalog_sha256: &str,
    case_id: &str,
) -> Result<CaseInputs, ReaderError> {
    let mut reads = ReadSet::default();
    let catalog = reads.json(catalog_path, expected_catalog_sha256)?;
    let base = catalog_path
        .parent()
        .ok_or_else(|| invalid("catalog path has no parent"))?;
    let schema = text(&catalog, "schema")?;
    require(
        schema.starts_with("jwallet-php-") && schema.ends_with("-fixture-suite-v1"),
        "unsupported catalog schema",
    )?;
    require(
        catalog["gate_passed"] == true && catalog["case_set_matches_discovery"] == true,
        "catalog did not pass",
    )?;
    require(
        catalog["source_before"] == catalog["source_after"],
        "catalog source changed during capture",
    )?;
    let rows = array(&catalog, "cases")?;
    let mut case_ids = BTreeSet::new();
    for row in rows {
        require(
            case_ids.insert(text(row, "case_id")?),
            "duplicate catalog case ID",
        )?;
        require(row["passed"] == true, "catalog contains failed case")?;
    }
    require(
        !rows.is_empty() && catalog["case_count"].as_u64() == Some(rows.len() as u64),
        "catalog case count mismatch",
    )?;
    let selected = rows
        .iter()
        .find(|row| row["case_id"] == case_id)
        .ok_or_else(|| invalid("case absent from reviewed catalog"))?;
    let tape_path = safe_join(base, text(selected, "input_tape_path")?)?;
    let case_directory = tape_path
        .parent()
        .ok_or_else(|| invalid("input path has no parent"))?;
    let within_case = |relative: &str| safe_join(case_directory, relative);
    let tape = reads.json(&tape_path, text(selected, "input_tape_sha256")?)?;
    let evidence = reads.json(
        &within_case("execution.json")?,
        text(selected, "evidence_sha256")?,
    )?;
    require(
        evidence["schema"] == "jwallet-php-fixture-replay-evidence-v1"
            && evidence["case_id"] == case_id,
        "case evidence identity mismatch",
    )?;
    require(
        evidence["gate_passed"] == true && evidence["input_tapes_equal"] == true,
        "case replay did not pass",
    )?;
    require(
        evidence["source_before"] == evidence["source_after"]
            && evidence["source_before"] == catalog["source_before"],
        "case source anchors mismatch",
    )?;
    require(
        evidence["fixture_profile"] == catalog["fixture_profile"]
            && tape["profile"] == evidence["fixture_profile"],
        "fixture profile mismatch",
    )?;
    let anchors = &evidence["source_before"];
    require(anchors["file_count"] == 432, "pinned source count mismatch")?;
    reads.bytes(
        &within_case("runner-source.py")?,
        text(anchors, "runner_sha256")?,
    )?;
    reads.bytes(
        &within_case("instrumentation-source.php")?,
        text(anchors, "instrumentation_sha256")?,
    )?;
    reads.bytes(
        &safe_join(workspace_root, "tools/php-oracle/composer.lock")?,
        text(anchors, "composer_lock_sha256")?,
    )?;

    let discovery = reads.json(
        &workspace_root.join("tools/fixture-tape/portable/phpunit-cases.json"),
        text(&catalog, "runtime_discovery_sha256")?,
    )?;
    require(
        discovery["reference_commit"] == "8d1b74ba3d24e98821fe4391633b7d910a91159a",
        "reference commit mismatch",
    )?;
    let discovered = array(&discovery, "cases")?;
    let matches: Vec<_> = discovered
        .iter()
        .filter(|row| row["case_id"] == case_id)
        .collect();
    require(matches.len() == 1, "case is not uniquely discovered in PHP")?;
    let source = matches[0];
    let source_cases: BTreeSet<_> = discovered
        .iter()
        .filter(|row| row["source_path"] == source["source_path"])
        .map(|row| text(row, "case_id"))
        .collect::<Result<_, _>>()?;
    require(
        source_cases == case_ids,
        "catalog does not cover the exact discovered source case set",
    )?;
    require(
        discovery["dependency_lock_sha256"] == anchors["composer_lock_sha256"],
        "discovery dependency lock mismatch",
    )?;
    let source_path = safe_join(workspace_root, text(source, "source_path")?)?;
    let original_bytes = reads.bytes(&source_path, text(source, "source_file_sha256")?)?;
    let original = std::str::from_utf8(&original_bytes)
        .map_err(|error| invalid(format!("original source encoding: {error}")))?;
    let import = "use Bavix\\Wallet\\Test\\Infra\\TestCase;";
    require(
        original.matches(import).count() == 1,
        "unexpected original test-host import",
    )?;
    let expected_derived = original.replacen(
        import,
        "use JwalletFixture\\FixtureTestCase as TestCase;",
        1,
    );
    let filename = source_path
        .file_name()
        .ok_or_else(|| invalid("source path has no filename"))?;
    for stage in ["capture", "replay"] {
        let run = &evidence[stage];
        require(
            run["passed"] == true
                && run["exit_code"] == 0
                && run["assertions"].as_u64().is_some_and(|n| n > 0),
            "native PHPUnit run did not pass with assertions",
        )?;
        let stage_directory = within_case(stage)?;
        let derived_path = safe_join(
            &stage_directory,
            filename
                .to_str()
                .ok_or_else(|| invalid("source filename encoding"))?,
        )?;
        let derived = reads.bytes(&derived_path, text(run, "derived_sha256")?)?;
        require(
            derived == expected_derived.as_bytes(),
            "derived test changed original scenario",
        )?;
        reads.bytes(
            &safe_join(&stage_directory, "junit.xml")?,
            text(run, "junit_sha256")?,
        )?;
        let observed_tape = reads.json(
            &safe_join(&stage_directory, "tape.json")?,
            text(run, "tape_sha256")?,
        )?;
        require(
            observed_tape == tape,
            "native run input tape differs from selected tape",
        )?;
    }
    require(
        evidence["capture"]["assertions"] == evidence["replay"]["assertions"],
        "native original assertion totals differ",
    )?;
    let replay = reads.json(
        &within_case("replay.json")?,
        text(&evidence["replay"], "tape_sha256")?,
    )?;
    require(replay == tape, "replay input tape differs")?;
    let mut inputs = decode_tape(&tape, case_id)?;
    inputs.verified_dependency_paths = reads.paths.into_iter().collect();
    Ok(inputs)
}

fn invalid(message: impl Into<String>) -> ReaderError {
    ReaderError(message.into())
}
fn require(condition: bool, message: &str) -> Result<(), ReaderError> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, ReaderError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid(format!("missing/non-string {key}")))
}
fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value], ReaderError> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(format!("missing/non-array {key}")))
}
fn keys(value: &Value, expected: &[&str]) -> Result<(), ReaderError> {
    let object = value
        .as_object()
        .ok_or_else(|| invalid("expected object"))?;
    require(
        object.len() == expected.len() && expected.iter().all(|key| object.contains_key(*key)),
        "unexpected/missing typed input fields",
    )
}

fn safe_join(base: &Path, relative: &str) -> Result<PathBuf, ReaderError> {
    let path = Path::new(relative);
    require(
        !relative.is_empty()
            && path
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_))),
        "unsafe relative input path",
    )?;
    let canonical_base = base
        .canonicalize()
        .map_err(|error| invalid(format!("input base path: {error}")))?;
    let target = canonical_base
        .join(path)
        .canonicalize()
        .map_err(|error| invalid(format!("input path: {error}")))?;
    require(
        target.starts_with(&canonical_base),
        "input symlink path escapes base",
    )?;
    Ok(target)
}

#[derive(Default)]
struct ReadSet {
    paths: BTreeSet<PathBuf>,
}
impl ReadSet {
    fn bytes(&mut self, path: &Path, expected: &str) -> Result<Vec<u8>, ReaderError> {
        require(
            expected.len() == 64
                && expected
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "invalid SHA256 anchor",
        )?;
        let bytes = std::fs::read(path)
            .map_err(|error| invalid(format!("read {}: {error}", path.display())))?;
        let actual: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        require(actual == expected, "input SHA256 mismatch")?;
        self.paths.insert(
            path.canonicalize()
                .map_err(|error| invalid(format!("input path: {error}")))?,
        );
        Ok(bytes)
    }
    fn json(&mut self, path: &Path, expected: &str) -> Result<Value, ReaderError> {
        serde_json::from_slice(&self.bytes(path, expected)?)
            .map_err(|error| invalid(format!("input JSON: {error}")))
    }
}

fn raw_value(value: &Value) -> Result<RawValue, ReaderError> {
    let kind = text(value, "type")?;
    keys(
        value,
        if kind == "null" {
            &["type"]
        } else {
            &["type", "value"]
        },
    )?;
    match kind {
        "null" => Ok(RawValue::Null),
        "bool" => value["value"]
            .as_bool()
            .map(RawValue::Bool)
            .ok_or_else(|| invalid("non-boolean fixture bool")),
        "int" => {
            let integer = text(value, "value")?;
            let digits = integer.strip_prefix('-').unwrap_or(integer);
            require(
                !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit())
                    && (digits.len() == 1 || !digits.starts_with('0'))
                    && integer != "-0",
                "invalid canonical fixture integer",
            )?;
            Ok(RawValue::Integer(integer.to_owned()))
        }
        "string" => value["value"]
            .as_str()
            .map(|s| RawValue::Text(s.to_owned()))
            .ok_or_else(|| invalid("non-string fixture string")),
        "float64_bits" => {
            let bits = text(value, "value")?;
            require(
                bits.len() == 16
                    && bits
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "invalid float64 bits",
            )?;
            let bits = u64::from_str_radix(bits, 16)
                .map_err(|error| invalid(format!("float bits: {error}")))?;
            Ok(RawValue::Float64Bits(bits))
        }
        _ => Err(invalid("unsupported raw fixture type")),
    }
}

fn attributes(value: &Value, field: &str) -> Result<Vec<RawAttribute>, ReaderError> {
    let mut seen = BTreeSet::new();
    array(value, field)?
        .iter()
        .map(|entry| {
            keys(entry, &["name", "value"])?;
            let name = text(entry, "name")?;
            require(seen.insert(name), "duplicate fixture attribute")?;
            Ok(RawAttribute {
                name: name.to_owned(),
                value: raw_value(&entry["value"])?,
            })
        })
        .collect()
}

fn profile(value: &Value) -> Result<InputProfile, ReaderError> {
    keys(
        value,
        &[
            "app_timezone",
            "php_default_timezone",
            "php_version",
            "php_int_size",
            "precision",
            "serialize_precision",
        ],
    )?;
    let php_int_size = value["php_int_size"]
        .as_u64()
        .filter(|size| matches!(size, 4 | 8))
        .ok_or_else(|| invalid("invalid PHP integer width"))?;
    Ok(InputProfile {
        app_timezone: text(value, "app_timezone")?.into(),
        php_default_timezone: text(value, "php_default_timezone")?.into(),
        php_version: text(value, "php_version")?.into(),
        php_int_size,
        precision: text(value, "precision")?.into(),
        serialize_precision: text(value, "serialize_precision")?.into(),
    })
}

fn decode_tape(value: &Value, case_id: &str) -> Result<CaseInputs, ReaderError> {
    keys(
        value,
        &["schema", "case_id", "profile", "fixtures", "entropy"],
    )?;
    require(
        value["schema"] == "jwallet-host-fixture-tape-v1" && value["case_id"] == case_id,
        "fixture tape schema/case mismatch",
    )?;
    let fixtures = array(value, "fixtures")?
        .iter()
        .map(|fixture| {
            keys(
                fixture,
                &[
                    "class",
                    "logical_table",
                    "key_name",
                    "date_format",
                    "generated_attributes",
                    "creating_attributes",
                    "created_attributes",
                    "public_key",
                    "stored_row",
                ],
            )?;
            let mut generated_seen = BTreeSet::new();
            let generated_attributes = array(fixture, "generated_attributes")?
                .iter()
                .map(|v| {
                    let name = v
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| invalid("invalid generated attribute name"))?;
                    require(
                        generated_seen.insert(name),
                        "duplicate generated attribute name",
                    )?;
                    Ok(name.to_owned())
                })
                .collect::<Result<_, ReaderError>>()?;
            Ok(FixtureEntry {
                php_class: text(fixture, "class")?.into(),
                logical_table: text(fixture, "logical_table")?.into(),
                key_name: text(fixture, "key_name")?.into(),
                date_format: text(fixture, "date_format")?.into(),
                generated_attributes,
                creating_attributes: attributes(fixture, "creating_attributes")?,
                created_attributes: attributes(fixture, "created_attributes")?,
                public_key: raw_value(&fixture["public_key"])?,
                stored_row: attributes(fixture, "stored_row")?,
            })
        })
        .collect::<Result<_, ReaderError>>()?;
    let entropy = array(value, "entropy")?
        .iter()
        .map(|entry| {
            keys(entry, &["channel", "minimum", "maximum", "value"])?;
            let channel = text(entry, "channel")?;
            require(
                matches!(channel, "factory" | "test"),
                "unsupported entropy channel",
            )?;
            let integer = |key| {
                entry[key]
                    .as_i64()
                    .ok_or_else(|| invalid("invalid entropy integer"))
            };
            let minimum = integer("minimum")?;
            let maximum = integer("maximum")?;
            let value = integer("value")?;
            require(
                minimum <= value && value <= maximum,
                "entropy outside declared bounds",
            )?;
            Ok(EntropyEntry {
                channel: channel.into(),
                minimum,
                maximum,
                value,
            })
        })
        .collect::<Result<_, ReaderError>>()?;
    Ok(CaseInputs {
        case_id: case_id.into(),
        profile: profile(&value["profile"])?,
        fixtures,
        entropy,
        verified_dependency_paths: Vec::new(),
    })
}
