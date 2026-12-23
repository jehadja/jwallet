"""Validate independently emitted Jwallet v1 observation reports.

This checks supplied evidence, not whether a runtime executed wallet code.
Runners and assertion/trace reviews establish that separate requirement.
"""

import argparse
import json
import math
import re
import struct
import sys
from pathlib import Path
from typing import Any


class ParityError(ValueError):
    """The comparison evidence violates the parity contract."""


def _fail(path: str, reason: str) -> None:
    raise ParityError(f"{path}: {reason}")


def _fields(value: Any, required: set[str], path: str) -> None:
    if type(value) is not dict or set(value) != required:
        _fail(path, "missing or unknown fields")


def _text(value: Any, path: str) -> None:
    if type(value) is not str or not value:
        _fail(path, "expected nonempty string")


def _hash(value: Any, length: int, path: str) -> None:
    if type(value) is not str or not re.fullmatch(rf"[0-9a-f]{{{length}}}", value):
        _fail(path, f"expected lowercase {length}-hex digest")


def _version(value: Any, path: str) -> None:
    if type(value) is not int or value != 1:
        _fail(path, "unsupported schema version")


def _unique_labels(value: Any, path: str) -> None:
    if type(value) is not list or not value:
        _fail(path, "expected nonempty list")
    for item in value:
        _text(item, path)
    if len(set(value)) != len(value):
        _fail(path, "duplicate identifiers")


def _profile(value: Any, path: str) -> None:
    if type(value) is not dict or not value:
        _fail(path, "expected nonempty profile object")
    for key, scalar in value.items():
        _text(key, path)
        if scalar is not None and type(scalar) not in (str, bool, int):
            _fail(path, "profile values must be string, boolean, integer or null")


def _same(left: Any, right: Any) -> bool:
    return json.dumps(left, sort_keys=True, ensure_ascii=True) == json.dumps(
        right, sort_keys=True, ensure_ascii=True
    )


def _typed(value: Any, path: str, depth: int = 0) -> None:
    if depth > 128:
        _fail(path, "typed value nesting exceeds 128 levels")
    if type(value) is not dict or type(value.get("type")) is not str:
        _fail(path, "expected typed value")
    kind = value["type"]
    if kind == "null":
        _fields(value, {"type"}, path)
        return
    _fields(value, {"type", "value"}, path)
    actual = value["value"]
    if kind == "bool":
        if type(actual) is not bool:
            _fail(path, "expected JSON boolean")
    elif kind == "float64_bits":
        if type(actual) is not str or not re.fullmatch(r"[0-9a-f]{16}", actual):
            _fail(path, "expected 16 lowercase hex digits for IEEE-754 binary64")
        if not math.isfinite(struct.unpack(">d", bytes.fromhex(actual))[0]):
            _fail(path, "IEEE-754 binary64 observation must be finite")
    elif kind in ("int", "decimal", "float"):
        patterns = {
            "int": r"-?(?:0|[1-9][0-9]*)",
            "decimal": r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?",
            "float": r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?",
        }
        if type(actual) is not str or not re.fullmatch(patterns[kind], actual):
            _fail(path, f"expected {kind} encoded as validated numeric text")
        if kind == "int" and actual == "-0":
            _fail(path, "integer negative zero is not canonical")
        if kind == "float" and not math.isfinite(float(actual)):
            _fail(path, "float must be finite")
    elif kind == "string":
        if type(actual) is not str:
            _fail(path, "expected string")
    elif kind == "array":
        if type(actual) is not list:
            _fail(path, "expected ordered array")
        for index, item in enumerate(actual):
            _typed(item, f"{path}[{index}]", depth + 1)
    elif kind == "object":
        if type(actual) is not dict:
            _fail(path, "expected object mapping")
        for key, item in actual.items():
            if type(key) is not str:
                _fail(path, "object field names must be strings")
            _typed(item, f"{path}.{key}", depth + 1)
    elif kind == "map":
        if type(actual) is not list:
            _fail(path, "expected ordered typed map entries")
        seen = set()
        for index, entry in enumerate(actual):
            item_path = f"{path}[{index}]"
            _fields(entry, {"key", "value"}, item_path)
            _typed(entry["key"], item_path + ".key", depth + 1)
            if entry["key"]["type"] not in ("int", "string"):
                _fail(item_path, "map key must be typed integer or string")
            key = (entry["key"]["type"], entry["key"]["value"])
            if key in seen:
                _fail(item_path, "duplicate map key")
            seen.add(key)
            _typed(entry["value"], item_path + ".value", depth + 1)
    elif kind == "error":
        _fields(actual, {"class", "message", "code", "previous"}, path)
        _text(actual["class"], path + ".class")
        for key in ("message", "code"):
            if type(actual[key]) is not str:
                _fail(path + "." + key, "expected string")
        previous = actual["previous"]
        if previous is not None:
            if type(previous) is not dict or previous.get("type") != "error":
                _fail(path + ".previous", "expected null or typed error")
            _typed(previous, path + ".previous", depth + 1)
    else:
        _fail(path, "unknown typed value category")


def _manifest(expected: Any) -> None:
    _fields(
        expected,
        {
            "schema_version",
            "comparison_id",
            "reference_commit",
            "case_manifest_sha256",
            "scenario_manifest_sha256",
            "profile",
            "case_ids",
            "checkpoint_labels",
            "implementations",
        },
        "manifest",
    )
    _version(expected["schema_version"], "manifest.schema_version")
    _text(expected["comparison_id"], "manifest.comparison_id")
    _hash(expected["reference_commit"], 40, "manifest.reference_commit")
    for key in ("case_manifest_sha256", "scenario_manifest_sha256"):
        _hash(expected[key], 64, "manifest." + key)
    _profile(expected["profile"], "manifest.profile")
    _unique_labels(expected["case_ids"], "manifest.case_ids")
    _fields(
        expected["checkpoint_labels"],
        set(expected["case_ids"]),
        "manifest.checkpoint_labels",
    )
    for case_id, labels in expected["checkpoint_labels"].items():
        _unique_labels(labels, "manifest.checkpoint_labels." + case_id)
    _fields(expected["implementations"], {"php", "rust"}, "manifest.implementations")
    for language, implementation in expected["implementations"].items():
        _fields(
            implementation,
            {"source_sha256", "dependency_lock_sha256"},
            "manifest." + language,
        )
        for key, value in implementation.items():
            _hash(value, 64, "manifest." + language + "." + key)


def _report(expected: dict, report: Any, language: str) -> dict[str, list]:
    _fields(
        report,
        {
            "schema_version",
            "language",
            "comparison_id",
            "reference_commit",
            "case_manifest_sha256",
            "scenario_manifest_sha256",
            "profile",
            "source_sha256",
            "dependency_lock_sha256",
            "cases",
        },
        language,
    )
    _version(report["schema_version"], language + ".schema_version")
    if report["language"] != language:
        _fail(language, "incorrect report language")
    for key in (
        "comparison_id",
        "reference_commit",
        "case_manifest_sha256",
        "scenario_manifest_sha256",
        "profile",
    ):
        if not _same(report[key], expected[key]):
            _fail(language + "." + key, "provenance mismatch")
    for key in ("source_sha256", "dependency_lock_sha256"):
        if not _same(report[key], expected["implementations"][language][key]):
            _fail(language + "." + key, "implementation provenance mismatch")
    if type(report["cases"]) is not list:
        _fail(language + ".cases", "expected case list")
    cases = {}
    for case in report["cases"]:
        _fields(case, {"case_id", "status", "checkpoints"}, language + ".case")
        case_id = case["case_id"]
        _text(case_id, language + ".case_id")
        if case_id not in expected["case_ids"] or case_id in cases:
            _fail(language + "." + case_id, "unexpected or duplicate case")
        if case["status"] != "passed":
            _fail(language + "." + case_id, "case did not pass")
        if type(case["checkpoints"]) is not list:
            _fail(language + "." + case_id, "expected checkpoint list")
        labels = []
        for checkpoint in case["checkpoints"]:
            _fields(checkpoint, {"label", "kind", "actual"}, language + ".checkpoint")
            _text(checkpoint["label"], language + ".checkpoint.label")
            _text(checkpoint["kind"], language + ".checkpoint.kind")
            if checkpoint["kind"] not in {
                "assertion",
                "exception",
                "state",
                "return",
                "event",
                "interaction",
            }:
                _fail(language + ".checkpoint.kind", "unsupported checkpoint kind")
            labels.append(checkpoint["label"])
            _typed(
                checkpoint["actual"],
                language + "." + case_id + "." + checkpoint["label"],
            )
        if labels != expected["checkpoint_labels"][case_id]:
            _fail(
                language + "." + case_id, "missing, duplicate or reordered checkpoints"
            )
        cases[case_id] = case["checkpoints"]
    if set(cases) != set(expected["case_ids"]):
        _fail(language + ".cases", "missing expected cases")
    return cases


def compare_reports(expected: Any, php: Any, rust: Any) -> dict[str, int]:
    """Reject incomplete evidence and compare all ordered typed checkpoints."""
    _manifest(expected)
    php_cases = _report(expected, php, "php")
    rust_cases = _report(expected, rust, "rust")
    for case_id in expected["case_ids"]:
        if not _same(php_cases[case_id], rust_cases[case_id]):
            _fail(case_id, "checkpoint mismatch")
    return {"matched_cases": len(expected["case_ids"])}


def _pairs(pairs: list[tuple[str, Any]]) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            raise ParityError("JSON contains duplicate object keys")
        result[key] = value
    return result


def _constant(value: str) -> None:
    raise ParityError("JSON contains nonfinite constant " + value)


def load_json(path: Path) -> Any:
    """Read strict JSON without losing duplicate keys or accepting NaN/Infinity."""
    try:
        return json.loads(
            path.read_text(), object_pairs_hook=_pairs, parse_constant=_constant
        )
    except (OSError, UnicodeError, json.JSONDecodeError, RecursionError) as error:
        raise ParityError(f"cannot read valid JSON from {path}: {error}") from error


def main() -> int:
    """Return 1 for rejected evidence and 0 for a match; CLI usage errors use 2."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("php_report", type=Path)
    parser.add_argument("rust_report", type=Path)
    args = parser.parse_args()
    try:
        result = compare_reports(
            load_json(args.manifest),
            load_json(args.php_report),
            load_json(args.rust_report),
        )
    except ParityError as error:
        print(str(error), file=sys.stderr)
        return 1
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
