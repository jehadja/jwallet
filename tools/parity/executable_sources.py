"""Actual executable dependency provenance, with immutable source validation.

PHP vendor is checked against an explicitly sealed locked-install baseline.
Rust registry source is checked against the actual cached archive's Cargo.lock
SHA256, then the complete extracted file contents. Only ADR-0006's exact pinned
SDK override is reconstructed and accepted; all other git/path/patch sources
fail closed. This module never edits dependency sources.
"""
import hashlib
import json
from pathlib import Path, PurePosixPath
import subprocess
import tarfile
import tomllib

from compare import ParityError, load_json


def digest(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def tree_manifest(root):
    root=Path(root).resolve();files={}
    if not root.is_dir():raise ParityError('executable source directory is missing')
    for path in sorted(root.rglob('*')):
        if path.is_symlink():raise ParityError('executable source symlink requires explicit review: '+str(path))
        if path.is_file():files[str(path.relative_to(root))]=digest(path)
    if not files:raise ParityError('empty executable source tree')
    return {'files':files,'manifest_sha256':hashlib.sha256(json.dumps(files,sort_keys=True,separators=(',',':')).encode()).hexdigest()}


def verify_tree(root,expected):
    actual=tree_manifest(root)
    if actual!=expected:raise ParityError('actual executable dependency files differ from sealed baseline: '+str(root))
    return actual


def verify_php_vendor(root,expected):
    # PHPUnit writes this exact JSON cache during otherwise unrelated native
    # runs. It is data, never included PHP code. Everything else stays sealed.
    runtime_paths={'bin/.phpunit.result.cache'}
    actual=tree_manifest(root)
    executable={name:value for name,value in actual['files'].items()if name not in runtime_paths}
    sealed={name:value for name,value in expected['files'].items()if name not in runtime_paths}
    if executable!=sealed:
        raise ParityError('actual executable dependency files differ from sealed baseline: '+str(root))
    return {'executable_source':{'files':executable,'manifest_sha256':hashlib.sha256(json.dumps(executable,sort_keys=True,separators=(',',':')).encode()).hexdigest()},'runtime_artifacts':{name:value for name,value in actual['files'].items()if name in runtime_paths},'runtime_artifact_policy':'Only bin/.phpunit.result.cache is generated non-executable PHPUnit data; its actual hash remains recorded. Selected invocations disable result caching.'}


def rust_sources(root):
    root=Path(root).resolve()
    verbose=subprocess.check_output(['rustc','-vV'],text=True)
    host=next(line.split(': ',1)[1]for line in verbose.splitlines()if line.startswith('host: '))
    command=['cargo','metadata','--locked','--offline','--format-version','1','--filter-platform',host]
    metadata=json.loads(subprocess.check_output(command,cwd=root,text=True))
    selected={node['id']for node in metadata['resolve']['nodes']}
    lock=tomllib.loads((root/'Cargo.lock').read_text())
    checksums={(p['name'],p['version'],p.get('source')):p.get('checksum')for p in lock['package']}
    sdk_states=_sdk_states(root);sdk_selected=set()
    root_package=tomllib.loads((root/'Cargo.toml').read_text()).get('package',{})
    packages=[]
    for package in metadata['packages']:
        if package['id']not in selected:continue
        path=Path(package['manifest_path']).resolve().parent
        if path==root:
            if package['name']!=root_package.get('name')or package['version']!=root_package.get('version'):raise ParityError('invalid root workspace package identity')
            continue
        source=package['source']
        if source is None:
            approved=verify_approved_sdk_patch(root,package)
            if package['name'] in sdk_selected:raise ParityError('duplicate approved SDK dependency selection')
            sdk_selected.add(package['name']);packages.append(approved);continue
        if package['name'] in sdk_states:raise ParityError('approved SDK override was not the selected source')
        if sdk_states and package['name']=='laravel-rust'and package['version']!='0.2.0':raise ParityError('SDK approval does not authorize a framework facade upgrade')
        if not isinstance(source,str)or not source.startswith('registry+'):
            raise ParityError('unreviewed git/path/patch executable-source policy: '+package['id'])
        expected=checksums[(package['name'],package['version'],source)]
        archive=path.parents[2]/'cache'/path.parent.name/(package['name']+'-'+package['version']+'.crate')
        if not archive.is_file()or digest(archive)!=expected:
            raise ParityError('actual Cargo archive absent or differs from lock: '+str(archive))
        actual=tree_manifest(path);archived={}
        with tarfile.open(archive,'r:gz')as contents:
            for member in contents:
                if member.issym()or member.islnk():raise ParityError('registry source archive contains unreviewed link')
                if not member.isfile():continue
                relative=Path(member.name)
                if relative.is_absolute()or'..'in relative.parts or len(relative.parts)<2:
                    raise ParityError('registry source archive path escapes package')
                name=str(Path(*relative.parts[1:]));handle=contents.extractfile(member)
                if handle is None:raise ParityError('registry source file unreadable')
                archived[name]=hashlib.sha256(handle.read()).hexdigest()
        source_files={name:value for name,value in actual['files'].items()if name not in {'.cargo-ok','.cargo-checksum.json'}}
        if source_files!=archived:raise ParityError('actual registry source differs from locked cached archive: '+package['id'])
        packages.append({'id':package['id'],'source':source,'directory':str(path),'archive_sha256':expected,**actual})
    if set(sdk_states)!=sdk_selected:raise ParityError('approved SDK overrides missing from actual selected graph')
    return {'policy':'actual host-selected registry source equals locked cached archive; only ADR-0006 exact reconstructed SDK override permitted; all other path/git/patch rejected','metadata_command':command,'host':host,'packages':packages}

# ADR-0006/user-approved source contract. The mutable policy cannot widen this.
SDK_NAME = 'laravel-rust-database'
SDK_VERSION = '0.2.0'
SDK_VENDOR = 'vendor/laravel-rust-database-0.2.0'
SDK_ARCHIVE = 'vendor/archives/laravel-rust-database-0.2.0.crate'
SDK_POLICY = 'docs/architecture/framework-patches.json'
SDK_ARCHIVE_SHA256 = '891d1f329ffaf0adcb9a1a97ec791eb5c4ecdb59a802e1964e52871c26568f37'
SDK_BEFORE_SHA256 = '9b5125c8296e0115d820fca2dfa6463619b29f42e4aa5d8fecf0e9bad120adc3'
SDK_AFTER_SHA256 = 'c233cce79c7e95a8790652c51c79969fd56fb499444bfcaee733a22b72d70ef9'
SDK_PATCH_SHA256 = '1bafa81e1091e450197d5b3527f81ce784461851fd7e7349f50f724629502971'
SDK_FILE = 'src/db/neutral.rs'
SDK_FROM = '    pub(crate) fn in_transaction(&self) -> bool {'
SDK_TO = '    pub fn in_transaction(&self) -> bool {'
SDK_PATCH_FILE = 'tools/framework-probes/transaction-state/transaction-state-public-api.patch'
SDK_DECISION = 'docs/adr/0006-sdk-transaction-state-compatibility-patch.md'
SDK_REVIEW = 'docs/analysis/transaction-sdk-compatibility-probe-review.json'


def _bounded_input(root, name):
    relative=Path(name)
    if relative.is_absolute()or '..'in relative.parts:raise ParityError('approved SDK path is not root-relative')
    path=root/relative
    for parent in [path,*path.parents]:
        if parent==root:break
        if parent.is_symlink():raise ParityError('approved SDK input contains a symlink: '+name)
    if not path.resolve().is_relative_to(root)or not path.exists():raise ParityError('missing or escaping approved SDK input: '+name)
    return path


def _files_digest(files):
    return hashlib.sha256(json.dumps(files,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def _sdk_archive_files(path):
    if digest(path)!=SDK_ARCHIVE_SHA256:raise ParityError('approved SDK original archive differs from immutable checksum')
    files={}
    with tarfile.open(path,'r:gz')as archive:
        for member in archive:
            if member.issym()or member.islnk():raise ParityError('SDK original archive has an unreviewed link')
            if member.isdir():continue
            if not member.isfile():raise ParityError('SDK original archive has unsupported entry')
            name=PurePosixPath(member.name)
            if (name.is_absolute()or '..'in name.parts or len(name.parts)<2
                    or name.parts[0]!=SDK_NAME+'-'+SDK_VERSION or name.as_posix()!=member.name):
                raise ParityError('SDK archive member escapes its exact package prefix')
            relative=PurePosixPath(*name.parts[1:]).as_posix()
            if relative in files:raise ParityError('duplicate SDK archive member')
            handle=archive.extractfile(member)
            if handle is None:raise ParityError('unreadable SDK archive member')
            files[relative]=handle.read()
    if len(files)!=63:raise ParityError('approved SDK archive must contain exactly63 files')
    return files


def _visibility_sdk_state(root):
    root=Path(root).resolve()
    try:cargo=tomllib.loads((root/'Cargo.toml').read_text())
    except (OSError,tomllib.TOMLDecodeError)as error:raise ParityError('cannot read SDK override declaration')from error
    has_policy=(root/SDK_POLICY).exists()
    if not has_policy and 'patch'not in cargo and 'replace'not in cargo:return None
    if 'replace'in cargo or cargo.get('patch')!={'crates-io':{SDK_NAME:{'path':SDK_VENDOR}}}:
        raise ParityError('only the exact approved SDK Cargo patch declaration is allowed')
    policy_path=_bounded_input(root,SDK_POLICY);document=load_json(policy_path)
    fields={'schema_version','status','package','framework_facade_version','vendor_path','archive_path','original_archive_sha256','reviewed_patch_path','reviewed_patch_sha256','upstream_files','upstream_tree_sha256','patched_files','patched_tree_sha256','exact_change','MIT_license_path','decision','independent_probe_review','policy_limit'}
    expected_change={'path':SDK_FILE,'before_sha256':SDK_BEFORE_SHA256,'after_sha256':SDK_AFTER_SHA256,'replace_from':SDK_FROM,'replace_to':SDK_TO,'count':1}
    required={'schema_version':1,'status':'user_approved_exact_visibility_override','package':{'name':SDK_NAME,'version':SDK_VERSION},'framework_facade_version':'=0.2.0','vendor_path':SDK_VENDOR,'archive_path':SDK_ARCHIVE,'original_archive_sha256':SDK_ARCHIVE_SHA256,'reviewed_patch_path':SDK_PATCH_FILE,'reviewed_patch_sha256':SDK_PATCH_SHA256,'exact_change':expected_change,'MIT_license_path':SDK_VENDOR+'/LICENSE.md','decision':SDK_DECISION,'independent_probe_review':SDK_REVIEW}
    if not isinstance(document,dict)or set(document)!=fields:raise ParityError('unreviewed SDK policy schema')
    if (type(document['schema_version'])is not int or not isinstance(document['exact_change'],dict)
            or type(document['exact_change'].get('count'))is not int):
        raise ParityError('SDK policy version/count must be exact integers')
    if any(document.get(key)!=value for key,value in required.items()):raise ParityError('SDK policy differs from pinned approval contract')
    if not isinstance(document['policy_limit'],str)or not document['policy_limit']:raise ParityError('SDK policy limitation missing')
    archive_path=_bounded_input(root,SDK_ARCHIVE);vendor=_bounded_input(root,SDK_VENDOR)
    original=_sdk_archive_files(archive_path);before=original[SDK_FILE]
    if hashlib.sha256(before).hexdigest()!=SDK_BEFORE_SHA256 or before.count(SDK_FROM.encode())!=1:
        raise ParityError('SDK original neutral source differs from reviewed exact input')
    after=before.replace(SDK_FROM.encode(),SDK_TO.encode(),1)
    if hashlib.sha256(after).hexdigest()!=SDK_AFTER_SHA256:raise ParityError('SDK visibility patch differs from exact reviewed output')
    base_files={name:hashlib.sha256(data).hexdigest()for name,data in original.items()};patched_files={**base_files,SDK_FILE:SDK_AFTER_SHA256}
    if (document['upstream_files']!=base_files or document['patched_files']!=patched_files
            or document['upstream_tree_sha256']!=_files_digest(base_files)
            or document['patched_tree_sha256']!=_files_digest(patched_files)):
        raise ParityError('SDK manifests cannot authorize changes beyond the verified archive and one exact diff')
    actual=tree_manifest(vendor)
    if actual['files']!=patched_files:raise ParityError('actual SDK tree differs from exact63 reconstructed files')
    expected_directories={str(parent)for name in patched_files for parent in Path(name).parents if str(parent)!='.'}
    actual_directories={str(path.relative_to(vendor))for path in vendor.rglob('*')if path.is_dir()}
    if actual_directories!=expected_directories:raise ParityError('unreviewed SDK directory entries')
    patch_path=_bounded_input(root,SDK_PATCH_FILE)
    if digest(patch_path)!=SDK_PATCH_SHA256:raise ParityError('reviewed SDK patch artifact changed')
    inputs=[policy_path,archive_path,patch_path,_bounded_input(root,SDK_DECISION),_bounded_input(root,SDK_REVIEW)]
    inputs.extend(vendor/name for name in sorted(patched_files))
    return {'directory':str(vendor),'archive_path':str(archive_path),'archive_sha256':SDK_ARCHIVE_SHA256,'policy_path':str(policy_path),'policy_sha256':digest(policy_path),'approved_change':expected_change,'upstream_files':base_files,**actual,'input_files':{str(path.relative_to(root)):digest(path)for path in inputs}}


def _sdk_states(root):
    root=Path(root).resolve()
    policy=root/SDK_POLICY
    if policy.is_file() and load_json(policy).get('schema_version')==2:
        from native_sdk_sources import reviewed_states
        return reviewed_states(root)
    state=_visibility_sdk_state(root)
    return {} if state is None else {SDK_NAME:state}


def _sdk_state(root):
    return _sdk_states(root).get(SDK_NAME)


def verify_approved_sdk_patch(root,package):
    root=Path(root).resolve();states=_sdk_states(root)
    state=states.get(package.get('name'))
    if state is None:raise ParityError('selected path dependency is not an approved SDK package')
    manifest=package.get('manifest_path')
    if (package.get('version')!=SDK_VERSION or package.get('source')is not None
            or type(manifest)is not str):raise ParityError('selected SDK identity differs')
    path=Path(manifest)
    if not path.is_absolute()or path!=path.resolve()or path!=Path(state['directory'])/'Cargo.toml':
        raise ParityError('selected SDK manifest is not its exact canonical approved vendor path')
    return {'id':package['id'],'name':package['name'],'version':SDK_VERSION,'source':'approved-sdk-override',**state}


def approved_sdk_inputs(root):
    root=Path(root).resolve()
    if not (root/'Cargo.toml').exists() and not any((root/name).exists()or(root/name).is_symlink()for name in [SDK_POLICY,SDK_VENDOR,SDK_ARCHIVE]):return []
    names={name for state in _sdk_states(root).values() for name in state['input_files']}
    return [root/name for name in sorted(names)]
