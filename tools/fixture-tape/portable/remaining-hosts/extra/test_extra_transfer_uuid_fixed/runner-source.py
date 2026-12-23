"""Capture real host-model inputs and replay the unchanged original PHP case.

Bounded to the explicitly listed original suites / SQLite. No Rust parity claim.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ORACLE = ROOT / "tools/php-oracle/.work/reference"
RELATIVE = Path("tests/Units/Domain/ProductTest.php")
CASE = "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay"
SUITES = {"product": (RELATIVE, 10), "cart": (Path("tests/Units/Domain/CartTest.php"), 9)}
COMMERCE = {
    'cart-receiving': ('CartReceivingTest', 7), 'tax': ('TaxTest', 3),
    'min-max-tax': ('MinTaxTest', 2), 'discount': ('DiscountTest', 9),
    'discount-tax': ('DiscountTaxTest', 8), 'merchant-fee': ('MerchantFeeDeductibleTest', 6),
    'gift': ('GiftTest', 3), 'gift-discount': ('GiftDiscountTest', 2),
    'gift-discount-tax': ('GiftDiscountTaxTest', 2), 'multi-wallet-gift': ('MultiWalletGiftTest', 1),
}
SUITES.update({name: (Path('tests/Units/Domain/' + cls + '.php'), count) for name, (cls, count) in COMMERCE.items()})
SUITES['stress'] = (Path('tests/Units/Domain/Issue1000StressTest.php'), 1)
TAILS = {'eager': ('EagerLoadingTest', 4), 'events': ('EventTest', 8), 'multi-wallet': ('MultiWalletTest', 24)}
SUITES.update({name: (Path('tests/Units/Domain/' + cls + '.php'), count) for name, (cls, count) in TAILS.items()})
HOST_REMAINDER = {
    'api-transaction': ('Api/TransactionHandlerTest', 1),
    'api-transfer': ('Api/TransferHandlerTest', 1),
    'balance': ('Domain/BalanceTest', 12), 'block': ('Domain/BlockTest', 1),
    'confirm': ('Domain/ConfirmTest', 19), 'credit': ('Domain/CreditWalletTest', 3),
    'exchange': ('Domain/ExchangeTest', 6), 'extra': ('Domain/ExtraTest', 7),
    'model-table': ('Domain/ModelTableTest', 6),
    'silently-discarding': ('Domain/SilentlyDiscardingTest', 3),
    'soft-deletes': ('Domain/SoftDeletesTest', 6),
    'state-context': ('Domain/StateContextTest', 9), 'state': ('Domain/StateTest', 3),
    'transaction-float': ('Domain/TransactionAmountFloatAccessorTest', 1),
    'transaction-filters': ('Domain/TransactionsFilterTest', 4),
    'wallet-extension': ('Domain/WalletExtensionTest', 3),
    'wallet-float': ('Domain/WalletFloatTest', 15), 'wallet': ('Domain/WalletTest', 19),
    'expanded-wallet': ('Expand/WalletTest', 1),
    'atomic': ('Service/AtomicServiceTest', 3), 'bookkeeper': ('Service/BookkeeperTest', 4),
    'wallet-projection': ('Service/WalletRepositoryProjectionTest', 1),
    'wallet-service': ('Service/WalletTest', 5),
}
SUITES.update({name: (Path('tests/Units/' + cls + '.php'), count)
               for name, (cls, count) in HOST_REMAINDER.items()})


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_snapshot():
    files = []
    for line in (ROOT / "docs/porting/upstream-files.sha256").read_text().splitlines():
        expected, name = line.split("  ", 1)
        relative = Path(name).relative_to("laravel-wallet")
        for path in (ROOT / name, ORACLE / relative):
            if sha(path) != expected:
                raise ValueError("Changed pinned source: " + str(path))
        files.append([str(relative), expected])
    original_status = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT / "laravel-wallet", text=True)
    if original_status:
        raise ValueError("Pinned source is dirty")
    if sha(ORACLE / "composer.lock") != sha(ROOT / "tools/php-oracle/composer.lock"):
        raise ValueError("Oracle dependency lock differs")
    return {"file_count": len(files), "manifest_sha256": hashlib.sha256(json.dumps(files).encode()).hexdigest(),
            "composer_lock_sha256": sha(ORACLE / "composer.lock"), "instrumentation_sha256": sha(HERE / "tape.php"),
            "runner_sha256": sha(Path(__file__))}


def run_case(output, mode, input_path=None, case_id=CASE):
    output.mkdir(parents=True, exist_ok=True)
    discovered = json.loads((ROOT / "tests/parity/discovery/phpunit-cases.json").read_text())["cases"]
    matches = [row for row in discovered if row['case_id'] == case_id]
    supported_paths = {'laravel-wallet/' + str(relative) for relative, _ in SUITES.values()}
    if len(matches) != 1 or matches[0]['source_path'] not in supported_paths:
        raise ValueError("Case is not in the pinned supported discovery")
    relative = Path(matches[0]['source_path']).relative_to('laravel-wallet')
    source = (ORACLE / relative).read_text()
    original_import = "use Bavix\\Wallet\\Test\\Infra\\TestCase;"
    if source.count(original_import) != 1:
        raise ValueError("Unexpected original host import")
    derived = output / relative.name
    derived.write_text(source.replace(original_import, "use JwalletFixture\\FixtureTestCase as TestCase;"))
    configuration = ET.Element("phpunit", {"bootstrap": str(HERE / "tape.php"), "colors": "false", "cacheResult": "false"})
    ET.SubElement(ET.SubElement(ET.SubElement(configuration, "testsuites"), "testsuite", {"name": "Fixture replay"}), "file").text = str(derived)
    config_path = output / "phpunit.xml"
    ET.ElementTree(configuration).write(config_path, encoding="utf-8", xml_declaration=True)
    tape_path = output / "tape.json"
    junit_path = output / "junit.xml"
    env = {**os.environ, "DB_CONNECTION": "testing", "DB_DATABASE": ":memory:", "WALLET_CACHE_DRIVER": "array", "WALLET_LOCK_DRIVER": "array",
           "JWALLET_FIXTURE_MODE": mode, "JWALLET_FIXTURE_OUTPUT": str(tape_path)}
    if input_path is not None:
        env["JWALLET_FIXTURE_INPUT"] = str(input_path)
    command = ["php", "-d", "precision=14", "-d", "serialize_precision=-1", "vendor/bin/phpunit", "--configuration", str(config_path),
               "--filter", "::" + case_id.rsplit("::", 1)[1] + "$", "--no-coverage", "--colors=never", "--log-junit", str(junit_path)]
    result = subprocess.run(command, cwd=ORACLE, env=env, text=True, capture_output=True, timeout=60)
    (output / "stdout.log").write_text(result.stdout)
    (output / "stderr.log").write_text(result.stderr)
    cases = list(ET.parse(junit_path).getroot().iter("testcase")) if junit_path.exists() else []
    passed = result.returncode == 0 and len(cases) == 1 and cases[0].attrib["class"] + "::" + cases[0].attrib["name"] == case_id and not list(cases[0]) and int(cases[0].attrib["assertions"]) > 0
    return {"passed": passed, "exit_code": result.returncode, "command": command, "stdout": result.stdout, "stderr": result.stderr,
            "assertions": int(cases[0].attrib["assertions"]) if len(cases) == 1 else None,
            "derived_sha256": sha(derived), "junit_sha256": sha(junit_path) if junit_path.exists() else None,
            "tape_sha256": sha(tape_path) if tape_path.exists() else None}


def capture_and_replay(output, case_id=CASE):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    before = source_snapshot()
    captured = run_case(output / "capture", "capture", case_id=case_id)
    capture_path = output / "capture.json"
    if captured["passed"]:
        capture_path.write_bytes((output / "capture/tape.json").read_bytes())
        replayed = run_case(output / "replay", "replay", capture_path, case_id)
        if (output / "replay/tape.json").exists():
            (output / "replay.json").write_bytes((output / "replay/tape.json").read_bytes())
    else:
        replayed = {"passed": False, "reason": "Original expectations did not pass during capture"}
    after = source_snapshot()
    equal = (output / "replay.json").exists() and json.loads(capture_path.read_text()) == json.loads((output / "replay.json").read_text())
    report = {"schema": "jwallet-php-fixture-replay-evidence-v1", "case_id": case_id, "source_before": before, "source_after": after,
              "fixture_profile": json.loads(capture_path.read_text())["profile"] if captured['passed'] else None,
              "capture": captured, "replay": replayed, "input_tapes_equal": equal,
              "gate_passed": captured["passed"] and replayed["passed"] and before == after and equal,
              "limitation": "One PHP-only original case on SQLite; host fixture inputs only. No Rust execution or wallet parity."}
    (output / "runner-source.py").write_bytes(Path(__file__).read_bytes())
    (output / "instrumentation-source.php").write_bytes((HERE / "tape.php").read_bytes())
    (output / "execution.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def capture_suite(output, suite):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    before = source_snapshot()
    discovery = ROOT / "tests/parity/discovery/phpunit-cases.json"
    relative, count = SUITES[suite]
    expected = sorted(row['case_id'] for row in json.loads(discovery.read_text())["cases"]
                      if row['source_path'] == 'laravel-wallet/' + str(relative))
    if len(expected) != count or len(set(expected)) != count:
        raise ValueError("Unexpected discovered fixture suite case set")
    reports = [capture_and_replay(output / case.rsplit('::', 1)[1], case) for case in expected]
    after = source_snapshot()
    exact = sorted(r['case_id'] for r in reports) == expected
    profiles = [r['fixture_profile'] for r in reports]
    profile_equal = bool(profiles[0]) and all(p == profiles[0] for p in profiles)
    report = {"schema": "jwallet-php-" + suite + "-fixture-suite-v1", "source_before": before, "source_after": after,
              "fixture_profile": profiles[0] if profile_equal else None,
              "runtime_discovery_sha256": sha(discovery), "case_count": len(reports), "case_set_matches_discovery": exact,
              "capture_assertions": sum(r['capture'].get('assertions') or 0 for r in reports),
              "replay_assertions": sum(r['replay'].get('assertions') or 0 for r in reports),
              "cases": [{"case_id": r['case_id'], "passed": r['gate_passed'],
                         "evidence_sha256": sha(output / r['case_id'].rsplit('::', 1)[1] / 'execution.json'),
                         "input_tape_path": r['case_id'].rsplit('::', 1)[1] + '/capture.json',
                         "input_tape_sha256": sha(output / r['case_id'].rsplit('::', 1)[1] / 'capture.json') if r['capture']['passed'] else None} for r in reports],
              "gate_passed": before == after and exact and profile_equal and all(r['gate_passed'] for r in reports),
              "limitation": "PHP capture/replay input proof only; no Rust wallet execution or matched cases."}
    (output / "execution.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def capture_product_suite(output):
    return capture_suite(output, 'product')


def capture_cart_suite(output):
    return capture_suite(output, 'cart')


def capture_remaining_commerce(output):
    return [capture_suite(output / name, name) for name in COMMERCE]


def capture_stress_suite(output):
    return capture_suite(output, 'stress')


def capture_tail_suites(output):
    return [capture_suite(output / name, name) for name in TAILS]


def capture_host_remainder(output):
    return [capture_suite(output / name, name) for name in HOST_REMAINDER]


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--suite', choices=('single', 'commerce', 'tails', 'remaining-hosts', *SUITES), default='single')
    args = parser.parse_args()
    if args.suite in ('commerce', 'tails', 'remaining-hosts'):
        output = HERE / ('evidence/' + args.suite)
        runner = {'commerce': capture_remaining_commerce, 'tails': capture_tail_suites,
                  'remaining-hosts': capture_host_remainder}[args.suite]
        reports = runner(output)
        report = {'gate_passed': all(r['gate_passed'] for r in reports), 'suite_count': len(reports),
                  'case_count': sum(r['case_count'] for r in reports), 'reports': reports}
        (output / 'execution.json').write_text(json.dumps(report, indent=2) + '\n')
    else:
        report = capture_suite(HERE / ('evidence/' + args.suite + '-suite'), args.suite) if args.suite != 'single' else capture_and_replay(HERE / "evidence/product-test-pay")
    print(json.dumps(report, indent=2))
    sys.exit(0 if report["gate_passed"] else 1)
