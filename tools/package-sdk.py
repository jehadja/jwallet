#!/usr/bin/env python3
"""Build/check the reviewed SDK distribution without changing Cargo configuration."""
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import stat
import tarfile

ROOT = Path(__file__).resolve().parent.parent
POLICY = 'docs/architecture/framework-patches.json'
ARCHIVE = 'vendor/archives/laravel-rust-database-0.2.0-jwallet-compat.tar.gz'
PATCH = 'vendor/archives/database-precommit-compatibility.patch'
VISIBILITY_PATCH = 'vendor/archives/transaction-state-public-api.patch'
DISTRIBUTION = 'docs/architecture/sdk-distribution.json'
PREFIX = 'laravel-rust-database-0.2.0'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def regular(relative):
    relative_path = PurePosixPath(relative)
    if relative_path.is_absolute() or '..' in relative_path.parts or str(relative_path) != relative:
        raise ValueError('noncanonical distribution input path')
    path = ROOT / relative
    for part in (path, *path.parents):
        if part == ROOT:
            break
        if part.is_symlink():
            raise ValueError(f'symlink rejected: {relative}')
    if not stat.S_ISREG(path.stat().st_mode):
        raise ValueError(f'not a regular file: {relative}')
    return path.read_bytes()


def reviewed():
    policy_bytes = regular(POLICY)
    policy = json.loads(policy_bytes)
    if policy['schema_version'] != 2 or policy['package'] != {'name': 'laravel-rust-database', 'version': '0.2.0'}:
        raise ValueError('unreviewed framework policy schema/package')
    if (policy['vendor_path'] != f'vendor/{PREFIX}'
            or policy['archive_path'] != f'vendor/archives/{PREFIX}.crate'
            or policy['reviewed_patch_path'] != 'tools/framework-probes/precommit/database-connection-callback-compatibility.patch'):
        raise ValueError('unreviewed distribution source locations')
    reviews = policy['independent_reviews']
    if len(reviews) != 4 or any(sha(regular(path)) != digest for path, digest in reviews.items()):
        raise ValueError('current SDK requires all four independently bound reviews')
    expected = policy['patched_files']
    if len(expected) != 64:
        raise ValueError('expected the exact reviewed 64-file SDK')
    files = {}
    for name, digest in sorted(expected.items()):
        relative = PurePosixPath(name)
        if relative.is_absolute() or '..' in relative.parts or str(relative) != name:
            raise ValueError(f'noncanonical source path: {name}')
        data = regular(f"{policy['vendor_path']}/{name}")
        if sha(data) != digest:
            raise ValueError(f'unreviewed SDK bytes: {name}')
        files[name] = data
    original = regular(policy['archive_path'])
    patch = regular(policy['reviewed_patch_path'])
    if sha(original) != policy['original_archive_sha256'] or sha(patch) != policy['reviewed_patch_sha256']:
        raise ValueError('retained original archive or reviewed patch hash mismatch')
    return policy, policy_bytes, files, patch


def encode(files, prefix=PREFIX):
    output = io.BytesIO()
    with gzip.GzipFile(filename='', mode='wb', fileobj=output, mtime=0, compresslevel=9) as compressed:
        with tarfile.open(fileobj=compressed, mode='w', format=tarfile.PAX_FORMAT) as archive:
            for name, data in sorted(files.items()):
                info = tarfile.TarInfo(f'{prefix}/{name}')
                info.size = len(data)
                info.mode = 0o644
                info.uid = info.gid = info.mtime = 0
                info.uname = info.gname = ''
                archive.addfile(info, io.BytesIO(data))
    return output.getvalue()


def validate(data, expected, prefix=PREFIX):
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
        members = archive.getmembers()
        names = [member.name for member in members]
        if names != [f'{prefix}/{name}' for name in sorted(expected)] or len(set(names)) != len(expected):
            raise ValueError('archive members differ from the reviewed SDK set')
        for member, (_, source) in zip(members, sorted(expected.items()), strict=True):
            if not member.isfile() or member.issym() or member.islnk():
                raise ValueError('archive contains a nonregular member')
            if (member.uid, member.gid, member.mtime, member.mode, member.uname, member.gname) != (0, 0, 0, 0o644, '', ''):
                raise ValueError('archive ownership/time/mode metadata differs')
            stream = archive.extractfile(member)
            if stream is None or stream.read() != source:
                raise ValueError(f'archive source mismatch: {member.name}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='verify existing artifacts without writing')
    args = parser.parse_args()
    policy, policy_bytes, files, patch = reviewed()
    historical = json.loads(regular('docs/architecture/framework-patches-visibility-only.json'))
    historical_patch = regular(historical['reviewed_patch_path'])
    if sha(historical_patch) != historical['reviewed_patch_sha256']:
        raise ValueError('historical visibility patch hash mismatch')
    data = encode(files)
    validate(data, files)
    manifest = {
        'schema_version': 1,
        'framework_policy': {'path': POLICY, 'sha256': sha(policy_bytes)},
        'source_archive': {'path': ARCHIVE, 'sha256': sha(data), 'files': len(files), 'prefix': PREFIX},
        'retained_original': {'path': policy['archive_path'], 'sha256': policy['original_archive_sha256']},
        'reviewed_combined_patch': {'source_path': policy['reviewed_patch_path'], 'package_path': PATCH, 'sha256': sha(patch)},
        'historical_visibility_patch': {'source_path': historical['reviewed_patch_path'], 'package_path': VISIBILITY_PATCH, 'sha256': sha(historical_patch)},
        'independent_reviews': policy['independent_reviews'],
        'source_files': {name: sha(content) for name, content in sorted(files.items())},
        'consumer_requirement': 'Extract the reviewed source archive and explicitly select its directory in the consumer workspace root [patch.crates-io].',
        'automatic_cargo_edits': False,
    }
    additions = []
    cache_policy = ROOT / 'docs/architecture/cache-framework-patches.json'
    if cache_policy.exists():
        # The same immutable source-selection verifier used by executable
        # captures authorizes every packaged byte; editable maps cannot widen it.
        import sys
        sys.path.insert(0, str(ROOT / 'tools/parity'))
        from native_sdk_sources import reviewed_states
        states = reviewed_states(ROOT)
        extra = {}
        for name in ['laravel-rust', 'laravel-rust-cache']:
            state = states[name]
            prefix = name + '-0.2.0'
            source = {key: regular(f'vendor/{prefix}/{key}') for key in state['files']}
            bundle = encode(source, prefix)
            validate(bundle, source, prefix)
            relative = f'vendor/archives/{prefix}-jwallet-compat.tar.gz'
            additions.append((relative, bundle))
            extra[name] = {'path': relative, 'sha256': sha(bundle), 'files': len(source),
                           'prefix': prefix, 'source_files': state['files'],
                           'original_archive': {'path': f'vendor/archives/{prefix}.crate',
                                                'sha256': state['archive_sha256']}}
        manifest['additional_source_archives'] = extra
        manifest['additional_framework_policy'] = {
            'path': str(cache_policy.relative_to(ROOT)), 'sha256': sha(cache_policy.read_bytes())}
    text = (json.dumps(manifest, indent=2, sort_keys=True) + '\n').encode()
    for name, content in [(ARCHIVE, data), (PATCH, patch), (VISIBILITY_PATCH, historical_patch),
                          *additions, (DISTRIBUTION, text)]:
        path = ROOT / name
        if args.check:
            if regular(name) != content:
                raise ValueError(f'distribution artifact differs: {name}')
        else:
            if path.is_symlink():
                raise ValueError(f'output symlink rejected: {name}')
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
    print(json.dumps({'mode': 'check' if args.check else 'write', 'files': len(files), 'archive_sha256': sha(data), 'distribution_sha256': sha(text)}))


if __name__ == '__main__':
    main()
