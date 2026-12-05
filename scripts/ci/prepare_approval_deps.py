#!/usr/bin/env python3
"""Resolve a review-only Ed25519 dependency candidate; never build or publish it."""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
DEPENDENCY = 'ed25519-dalek = { version = "=3.0.0", default-features = false, features = ["fast", "zeroize"] }\n'
UPSTREAM_REVISION = '07bef73ff85998a206cd2cea7f2605c801d0d1c9'


def candidate_manifest(original: str) -> str:
    if original.count('[dependencies]\n') != 1 or 'ed25519-dalek' in tomllib.loads(original)['dependencies']:
        raise ValueError('expected one baseline dependencies section without ed25519-dalek')
    return original.replace('[dependencies]\n', '[dependencies]\n' + DEPENDENCY)


def compare_registers(old: dict, new: dict) -> dict:
    retained = sorted(old.keys() & new.keys())
    for key in retained:
        if old[key] != new[key]:
            raise ValueError(f'already reviewed crate changed: {key}')
    return {'added': sorted(new.keys() - old.keys()),
            'removed': sorted(old.keys() - new.keys()), 'retained': retained}


def load_verifier(root: Path):
    spec = importlib.util.spec_from_file_location('vendor_verifier', root / 'scripts/ci/verify-vendor.py')
    if spec is None or spec.loader is None:
        raise RuntimeError('cannot load repository vendor verifier')
    verifier = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(verifier)
    return verifier


def write_json(path: Path, data: dict) -> None:
    path.write_text(json.dumps(data, indent=2, sort_keys=True) + '\n', encoding='utf-8')


def prepare(root: Path, out: Path) -> None:
    if out.exists():
        raise ValueError('review artifact destination must not exist')
    verifier = load_verifier(root)
    old_register = json.loads((root / 'vendor.lock.json').read_text(encoding='utf-8'))['crates']
    toolchain = tomllib.loads((root / 'rust-toolchain.toml').read_text(encoding='utf-8'))['toolchain']['channel']
    cargo = shutil.which('cargo')
    if not cargo:
        raise RuntimeError('pinned Cargo toolchain is not available')
    with tempfile.TemporaryDirectory(prefix='approval-deps-') as scratch:
        work = Path(scratch)
        (work / 'src').mkdir()
        (work / 'src/lib.rs').write_text('// resolution only; no code is built\n', encoding='utf-8')
        (work / 'Cargo.toml').write_text(candidate_manifest((root / 'Cargo.toml').read_text(encoding='utf-8')), encoding='utf-8')
        shutil.copyfile(root / 'Cargo.lock', work / 'Cargo.lock')
        env = {key: os.environ[key] for key in ('PATH', 'HOME', 'RUSTUP_HOME', 'SystemRoot', 'WINDIR') if key in os.environ}
        env.update(CARGO_HOME=str(work / 'cargo-home'), CARGO_REGISTRIES_CRATES_IO_PROTOCOL='sparse', CARGO_NET_RETRY='2')
        # No cargo build/check/test: resolving and vendoring is review preparation,
        # not permission to execute new build scripts or proc macros.
        subprocess.run([cargo, '+' + toolchain, 'fetch'], cwd=work, env=env, check=True, timeout=600)
        subprocess.run([cargo, '+' + toolchain, 'vendor', '--locked', '--versioned-dirs', 'vendor'], cwd=work, env=env, check=True, timeout=600)
        packages = tomllib.loads((work / 'Cargo.lock').read_text(encoding='utf-8'))['package']
        for package in packages:
            if 'source' in package and package['source'] != 'registry+https://github.com/rust-lang/crates.io-index':
                raise ValueError(f"unexpected non-registry source: {package['name']}")
        locked = verifier.lock_packages(str(work))
        candidate = {}
        details = {}
        for path in sorted((work / 'vendor').iterdir()):
            name, version = verifier.crate_manifest(str(path))
            key = f'{name} {version}'
            if path.name != f'{name}-{version}' or key in candidate:
                raise ValueError(f'unexpected vendored directory: {path.name}')
            verified_files = verifier.verify_files(str(path))
            checksum = json.loads((path / '.cargo-checksum.json').read_text(encoding='utf-8'))['package']
            if not checksum or locked.get(key) != checksum:
                raise ValueError(f'archive checksum mismatch for {key}')
            candidate[key] = {'archive': checksum, 'content': verifier.content_digest(str(path))}
            metadata = tomllib.loads((path / 'Cargo.toml').read_text(encoding='utf-8'))['package']
            details[key] = {'license': metadata.get('license'), 'repository': metadata.get('repository'),
                            'rust_version': metadata.get('rust-version'), 'verified_files': verified_files}
        if set(candidate) != set(locked) or 'ed25519-dalek 3.0.0' not in candidate:
            raise ValueError('resolved candidate does not contain the exact expected registry set')
        delta = compare_registers(old_register, candidate)
        out.mkdir(parents=True, exist_ok=False)
        for name in ('Cargo.toml', 'Cargo.lock'):
            shutil.copyfile(work / name, out / name)
        write_json(out / 'vendor.lock.candidate.json', {'format': 2, '_comment': 'REVIEW ONLY: not independently approved; do not publish or use as a production trust root.', 'crates': candidate})
        write_json(out / 'review.json', {'status': 'review_required', 'production_changed': False,
                   'vendor_published': False, 'new_code_executed': False, 'toolchain': toolchain,
                   'upstream': 'https://github.com/dalek-cryptography/curve25519-dalek/tree/' + UPSTREAM_REVISION + '/ed25519-dalek',
                   'baseline_lock_sha256': hashlib.sha256((root / 'Cargo.lock').read_bytes()).hexdigest(),
                   'candidate_lock_sha256': hashlib.sha256((out / 'Cargo.lock').read_bytes()).hexdigest(),
                   'delta': delta, 'new_crates': {key: details[key] | candidate[key] for key in delta['added']},
                   'required_reviews': ['independent source/checksum and license review', 'RustSec scan of candidate lock', 'platform and strict signature tests', 'maintainer authorization for immutable vendor publication']})


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', required=True, type=Path)
    args = parser.parse_args()
    prepare(ROOT, args.out.absolute())


if __name__ == '__main__':
    main()
