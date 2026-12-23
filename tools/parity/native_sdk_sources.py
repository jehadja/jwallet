"""Exact reviewed native SDK sources, independently pinned from editable policies.

This verifies source selection only. Behavioral results still require actual
execution. No registry source is edited and no arbitrary Cargo patch is accepted.
"""
import hashlib
import os
from pathlib import Path, PurePosixPath
import tarfile
import tomllib

from compare import ParityError, load_json


DATABASE_POLICY = 'docs/architecture/framework-patches.json'
DATABASE_POLICY_SHA = '51b641cedb5eef8ae2f3a772fe35d88a69659c35d7922d09abcc1ecf9af22446'
# Additional reviewed capabilities must add a separately pinned policy here.
CACHE_POLICY = 'docs/architecture/cache-framework-patches.json'
CACHE_POLICY_SHA = 'aa7019ec06c905532165433980b07cb5d24b6e783074abb6d2e678acbf4342da'


def need(condition, message):
    if not condition:
        raise ParityError(message)


def _original(path, name, checksum):
    from executable_sources import digest
    need(digest(path) == checksum, 'SDK original archive checksum differs')
    files = {}
    prefix = name + '-0.2.0'
    with tarfile.open(path, 'r:gz') as stream:
        for member in stream:
            relative = PurePosixPath(member.name)
            need(not member.issym() and not member.islnk()
                 and not relative.is_absolute() and '..' not in relative.parts
                 and relative.parts and relative.parts[0] == prefix
                 and relative.as_posix() == member.name.rstrip('/'), 'SDK archive path/type differs')
            if member.isdir():
                continue
            need(member.isfile() and len(relative.parts) >= 2, 'SDK archive entry is not a file')
            key = PurePosixPath(*relative.parts[1:]).as_posix()
            need(key not in files, 'duplicate SDK archive file')
            handle = stream.extractfile(member)
            need(handle is not None, 'SDK archive source is unreadable')
            files[key] = hashlib.sha256(handle.read()).hexdigest()
    need(bool(files), 'empty SDK source archive')
    return files


def _state(root, policy_path, policy_sha, policy, package):
    from executable_sources import _bounded_input, _files_digest, digest
    name = package['name']
    need(package['version'] == '0.2.0', 'reviewed SDK version differs')
    vendor_name = 'vendor/' + name + '-0.2.0'
    archive_name = 'vendor/archives/' + name + '-0.2.0.crate'
    need(policy['vendor_path'] == vendor_name and policy['archive_path'] == archive_name,
         'reviewed SDK locations differ')
    archive = _bounded_input(root, archive_name)
    upstream = _original(archive, name, policy['original_archive_sha256'])
    need(upstream == policy['upstream_files']
         and _files_digest(upstream) == policy['upstream_tree_sha256'], 'SDK original source map differs')
    expected = policy['patched_files']
    need(_files_digest(expected) == policy['patched_tree_sha256'], 'SDK patched source map differs')
    vendor = _bounded_input(root, vendor_name)
    actual, directories = {}, set()
    for directory, dirs, files in os.walk(vendor, followlinks=False):
        base = Path(directory)
        for item in list(dirs):
            path = base / item
            need(not path.is_symlink(), 'linked SDK directory')
            if base == vendor and item == 'target':
                # Existing standalone probe builds: never treated as source input.
                dirs.remove(item)
            else:
                directories.add(str(path.relative_to(vendor)))
        for item in files:
            path = base / item
            need(path.is_file() and not path.is_symlink(), 'nonregular SDK source file')
            actual[str(path.relative_to(vendor))] = digest(path)
    expected_dirs = {str(parent) for key in expected for parent in Path(key).parents if str(parent) != '.'}
    need(actual == expected and directories == expected_dirs, 'SDK source missing, added or changed')
    patch = _bounded_input(root, policy['reviewed_patch_path'])
    need(digest(patch) == policy['reviewed_patch_sha256'], 'reviewed SDK patch changed')
    reviews = []
    for relative, checksum in policy['independent_reviews'].items():
        review = _bounded_input(root, relative)
        need(digest(review) == checksum, 'independent SDK review changed')
        reviews.append(review)
    need(bool(reviews), 'independent SDK reviews missing')
    inputs = [policy_path, archive, patch, _bounded_input(root, policy['decision']),
              _bounded_input(root, 'tools/parity/native_sdk_sources.py'), *reviews]
    if 'historical_visibility_policy' in policy:
        inputs.append(_bounded_input(root, policy['historical_visibility_policy']))
    inputs.extend(vendor / key for key in sorted(expected))
    return {'directory': str(vendor), 'archive_path': str(archive),
            'archive_sha256': policy['original_archive_sha256'],
            'policy_path': str(policy_path), 'policy_sha256': policy_sha,
            'upstream_files': upstream, 'files': actual, 'manifest_sha256': _files_digest(actual),
            'input_files': {str(path.relative_to(root)): digest(path) for path in inputs}}


def reviewed_states(root):
    from executable_sources import _bounded_input, digest
    root = Path(root).resolve()
    policy_path = _bounded_input(root, DATABASE_POLICY)
    need(digest(policy_path) == DATABASE_POLICY_SHA, 'pinned database policy changed')
    database = load_json(policy_path)
    need(database['schema_version'] == 2
         and database['package'] == {'name': 'laravel-rust-database', 'version': '0.2.0'},
         'database SDK policy identity differs')
    specifications = [(policy_path, DATABASE_POLICY_SHA, database, database['package'])]
    cache_path = root / CACHE_POLICY
    if CACHE_POLICY_SHA is not None or cache_path.exists() or cache_path.is_symlink():
        need(CACHE_POLICY_SHA is not None, 'cache SDK policy has not been independently pinned')
        cache_path = _bounded_input(root, CACHE_POLICY)
        need(digest(cache_path) == CACHE_POLICY_SHA, 'pinned cache SDK policy changed')
        cache = load_json(cache_path)
        specifications.extend((cache_path, CACHE_POLICY_SHA, item, item['package']) for item in cache['packages'])
    expected = {'crates-io': {package['name']: {'path': policy['vendor_path']}
                            for _, _, policy, package in specifications}}
    cargo = tomllib.loads(_bounded_input(root, 'Cargo.toml').read_text())
    need('replace' not in cargo and cargo.get('patch') == expected, 'unreviewed SDK Cargo patch declaration')
    return {package['name']: _state(root, path, checksum, policy, package)
            for path, checksum, policy, package in specifications}
