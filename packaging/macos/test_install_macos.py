#!/usr/bin/env python3
"""Offline tests for packaging/macos/install.sh (safe on Linux and macOS)."""

from __future__ import annotations

import hashlib
import os
import pathlib
import subprocess
import tarfile
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT_PATH = REPO_ROOT / "packaging" / "macos" / "install.sh"


def run_installer(
    args: list[str],
    extra_env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env["KIVI_SKIP_OS_CHECK"] = "1"
    if extra_env:
        env.update(extra_env)
    return subprocess.run(
        ["bash", str(SCRIPT_PATH), *args],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


def create_synthetic_release_tarball(
    staging_root: pathlib.Path,
    asset_name: str,
    marker_text: str,
) -> tuple[pathlib.Path, str]:
    bundle_dir = staging_root / "payload" / "kiviTuner.app" / "Contents" / "MacOS"
    bundle_dir.mkdir(parents=True, exist_ok=True)
    binary = bundle_dir / "kivituner"
    binary.write_text(f"#!/bin/sh\necho '{marker_text}'\n", encoding="utf-8")
    binary.chmod(0o755)
    (staging_root / "payload" / "kiviTuner.app" / "Contents" / "Info.plist").write_text(
        "<plist><dict><key>CFBundleName</key><string>kiviTuner</string></dict></plist>\n",
        encoding="utf-8",
    )

    archive_path = staging_root / asset_name
    with tarfile.open(archive_path, "w:gz") as tar:
        tar.add(staging_root / "payload" / "kiviTuner.app", arcname="kiviTuner.app")
    digest = hashlib.sha256(archive_path.read_bytes()).hexdigest()
    return archive_path, digest


class TestMacOsInstallScript(unittest.TestCase):
    def test_syntax_help_and_self_check(self) -> None:
        syntax = subprocess.run(
            ["bash", "-n", str(SCRIPT_PATH)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

        help_res = run_installer(["--help"])
        self.assertEqual(help_res.returncode, 0, help_res.stderr)
        self.assertIn("--version", help_res.stdout)
        self.assertIn("--uninstall", help_res.stdout)

        check_res = run_installer(["--self-check"])
        self.assertEqual(check_res.returncode, 0, check_res.stderr)
        self.assertIn("self-check ok", check_res.stdout)

        script_text = SCRIPT_PATH.read_text(encoding="utf-8")
        self.assertNotIn("\u2014", script_text)

    def test_arch_normalization_and_dry_run(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            apps = pathlib.Path(tmp) / "Applications"
            arm = run_installer(
                ["--dry-run", "--version", "v0.1.14", "--arch", "arm64", "--dir", str(apps)]
            )
            self.assertEqual(arm.returncode, 0, arm.stderr)
            self.assertIn("asset=kiviTuner_0.1.14_aarch64.app.tar.gz", arm.stdout)
            self.assertIn("arch=aarch64", arm.stdout)

            intel = run_installer(
                ["--dry-run", "--version", "0.1.14", "--arch", "x86_64", "--dir", str(apps)]
            )
            self.assertEqual(intel.returncode, 0, intel.stderr)
            self.assertIn("asset=kiviTuner_0.1.14_x64.app.tar.gz", intel.stdout)
            self.assertIn("arch=x64", intel.stdout)

    def test_offline_install_upgrade_and_uninstall_preserve_user_data(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            home_dir = root / "home"
            apps_dir = home_dir / "Applications"
            user_data_dir = home_dir / "Library" / "Application Support" / "com.kivituner.app"
            user_data_dir.mkdir(parents=True, exist_ok=True)
            history_file = user_data_dir / "history.json"
            history_file.write_text('{"recent":["tune.bin"]}\n', encoding="utf-8")

            repo_v1 = root / "repo_v1"
            asset_v1 = "kiviTuner_0.1.14_aarch64.app.tar.gz"
            _, hash_v1 = create_synthetic_release_tarball(repo_v1, asset_v1, "v1-build")
            (repo_v1 / "SHA256SUMS.txt").write_text(f"{hash_v1}  {asset_v1}\n", encoding="utf-8")

            env_v1 = {
                "HOME": str(home_dir),
                "KIVI_RELEASE_BASE_URL": repo_v1.as_uri(),
            }
            install_res = run_installer(
                ["--version", "v0.1.14", "--arch", "arm64", "--dir", str(apps_dir)],
                extra_env=env_v1,
            )
            self.assertEqual(install_res.returncode, 0, install_res.stderr + install_res.stdout)

            installed_bin = apps_dir / "kiviTuner.app" / "Contents" / "MacOS" / "kivituner"
            self.assertTrue(installed_bin.is_file())
            self.assertIn("v1-build", installed_bin.read_text(encoding="utf-8"))
            self.assertEqual(history_file.read_text(encoding="utf-8"), '{"recent":["tune.bin"]}\n')

            repo_v2 = root / "repo_v2"
            asset_v2 = "kiviTuner_0.1.15_aarch64.app.tar.gz"
            _, hash_v2 = create_synthetic_release_tarball(repo_v2, asset_v2, "v2-build")
            (repo_v2 / "SHA256SUMS.txt").write_text(f"{hash_v2}  {asset_v2}\n", encoding="utf-8")

            env_v2 = {
                "HOME": str(home_dir),
                "KIVI_RELEASE_BASE_URL": repo_v2.as_uri(),
            }
            upgrade_res = run_installer(
                ["--version", "v0.1.15", "--arch", "aarch64", "--dir", str(apps_dir)],
                extra_env=env_v2,
            )
            self.assertEqual(upgrade_res.returncode, 0, upgrade_res.stderr + upgrade_res.stdout)
            self.assertIn("v2-build", installed_bin.read_text(encoding="utf-8"))
            self.assertEqual(history_file.read_text(encoding="utf-8"), '{"recent":["tune.bin"]}\n')

            uninstall_res = run_installer(
                ["--uninstall", "--dir", str(apps_dir)],
                extra_env={"HOME": str(home_dir)},
            )
            self.assertEqual(uninstall_res.returncode, 0, uninstall_res.stderr + uninstall_res.stdout)
            self.assertFalse((apps_dir / "kiviTuner.app").exists())
            self.assertTrue(history_file.is_file())

    def test_corrupted_sha256_fails_closed_without_replacing_existing_app(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            apps_dir = root / "Applications"
            existing_bin = apps_dir / "kiviTuner.app" / "Contents" / "MacOS" / "kivituner"
            existing_bin.parent.mkdir(parents=True, exist_ok=True)
            existing_bin.write_text("existing-good-app", encoding="utf-8")

            repo = root / "bad_repo"
            asset = "kiviTuner_0.1.14_x64.app.tar.gz"
            archive_path, _ = create_synthetic_release_tarball(repo, asset, "tampered")
            (repo / "SHA256SUMS.txt").write_text(f"{'0' * 64}  {asset}\n", encoding="utf-8")
            self.assertTrue(archive_path.is_file())

            res = run_installer(
                ["--version", "0.1.14", "--arch", "x64", "--dir", str(apps_dir)],
                extra_env={"KIVI_RELEASE_BASE_URL": repo.as_uri()},
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("SHA-256 verification failed", res.stderr)
            self.assertEqual(existing_bin.read_text(encoding="utf-8"), "existing-good-app")

    def test_rejects_version_path_traversal_and_malicious_tar_entries_and_supports_binary_sums(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            apps_dir = root / "Applications"

            # 1. Path traversal in --version must fail before network/disk access.
            for bad_ver in ["../../etc/passwd", "0.1.14/foo", "v1.0;rm", "0.1"]:
                res = run_installer(
                    ["--dry-run", "--version", bad_ver, "--arch", "arm64", "--dir", str(apps_dir)]
                )
                self.assertNotEqual(res.returncode, 0, f"expected rejection for {bad_ver}")
                self.assertIn("Invalid version", res.stderr)

            # 2. Archive containing parent traversal entry (../escape) must be rejected before extraction.
            evil_repo = root / "evil_repo"
            evil_repo.mkdir(parents=True, exist_ok=True)
            evil_asset = "kiviTuner_0.1.14_aarch64.app.tar.gz"
            evil_archive = evil_repo / evil_asset
            payload = root / "evil_payload.txt"
            payload.write_text("pwn", encoding="utf-8")
            with tarfile.open(evil_archive, "w:gz") as tar:
                tar.add(payload, arcname="../evil_escape.txt")
            evil_hash = hashlib.sha256(evil_archive.read_bytes()).hexdigest()
            (evil_repo / "SHA256SUMS.txt").write_text(
                f"{evil_hash} *{evil_asset}\n", encoding="utf-8"
            )
            res_evil = run_installer(
                ["--version", "0.1.14", "--arch", "arm64", "--dir", str(apps_dir)],
                extra_env={"HOME": str(root / "home"), "KIVI_RELEASE_BASE_URL": evil_repo.as_uri()},
            )
            self.assertNotEqual(res_evil.returncode, 0)
            self.assertIn("parent-directory traversal", res_evil.stderr)
            self.assertFalse((apps_dir / "evil_escape.txt").exists())

            # 3. Binary-mode SHA256SUMS (*filename) installs cleanly.
            star_repo = root / "star_repo"
            star_asset = "kiviTuner_0.1.14_aarch64.app.tar.gz"
            _, star_hash = create_synthetic_release_tarball(star_repo, star_asset, "star-ok")
            (star_repo / "SHA256SUMS.txt").write_text(
                f"{star_hash} *{star_asset}\n", encoding="utf-8"
            )
            res_star = run_installer(
                ["--version", "0.1.14", "--arch", "arm64", "--dir", str(apps_dir)],
                extra_env={"HOME": str(root / "home"), "KIVI_RELEASE_BASE_URL": star_repo.as_uri()},
            )
            self.assertEqual(res_star.returncode, 0, res_star.stderr + res_star.stdout)
            installed_bin = apps_dir / "kiviTuner.app" / "Contents" / "MacOS" / "kivituner"
            self.assertIn("star-ok", installed_bin.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
