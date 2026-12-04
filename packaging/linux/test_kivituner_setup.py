#!/usr/bin/env python3
"""Automated verification tests for standalone kivituner-setup Linux installer workstation."""

from __future__ import annotations

import hashlib
import importlib.machinery
import importlib.util
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

SETUP_PATH = pathlib.Path(__file__).resolve().with_name("kivituner-setup")


def load_setup_module():
    loader = importlib.machinery.SourceFileLoader("kivituner_setup", str(SETUP_PATH))
    spec = importlib.util.spec_from_loader("kivituner_setup", loader)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules["kivituner_setup"] = mod
    spec.loader.exec_module(mod)
    return mod


class TestKiviTunerLinuxSetup(unittest.TestCase):
    def test_fresh_install_upgrade_and_data_preservation(self) -> None:
        mod = load_setup_module()
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            home = root / "home"
            home.mkdir()
            prefix = root / "prefix"

            prev_home = os.environ.get("HOME")
            prev_xdg_data = os.environ.get("XDG_DATA_HOME")
            prev_xdg_cfg = os.environ.get("XDG_CONFIG_HOME")
            try:
                os.environ["HOME"] = str(home)
                os.environ["XDG_DATA_HOME"] = str(home / ".local" / "share")
                os.environ["XDG_CONFIG_HOME"] = str(home / ".config")

                # Populate pre-existing user calibration files & custom Blind V3 rulepack
                user_data = home / ".local" / "share" / "com.kivituner.app"
                user_cfg = home / ".config" / "com.kivituner.app"
                user_data.mkdir(parents=True)
                user_cfg.mkdir(parents=True)
                custom_rules = user_data / "rulepack_custom_v3.json"
                custom_rules.write_text('{"custom": true}', encoding="utf-8")
                user_proj = user_data / "my_tune.kiviproj"
                user_proj.write_bytes(b"USER-CALIBRATION-PROJECT-v1")
                user_prefs = user_cfg / "prefs.json"
                user_prefs.write_text('{"theme":"dark"}', encoding="utf-8")

                # Create fake v0.1.2 and v0.1.3 AppImages + SHA256SUMS.txt
                dl = root / "downloads"
                dl.mkdir()
                pkg_v1 = dl / "kiviTuner_0.1.2_amd64.AppImage"
                pkg_v2 = dl / "kiviTuner_0.1.3_amd64.AppImage"
                pkg_v1.write_bytes(b"APPIMAGE-V0.1.2-BIN")
                pkg_v2.write_bytes(b"APPIMAGE-V0.1.3-NEW-BIN")
                sums = (
                    f"{hashlib.sha256(pkg_v1.read_bytes()).hexdigest()}  {pkg_v1.name}\n"
                    f"{hashlib.sha256(pkg_v2.read_bytes()).hexdigest()}  {pkg_v2.name}\n"
                )
                (dl / "SHA256SUMS.txt").write_text(sums, encoding="utf-8")

                stages: list[str] = []
                logs: list[str] = []
                progress: list[tuple[int, str]] = []

                # 1. Install v0.1.2
                ok1, msg1, bin1 = mod.execute_install(
                    mod.InstallPlan(
                        mode="appimage",
                        package_path=pkg_v1,
                        prefix=prefix,
                        create_desktop_shortcut=False,
                        register_mime=True,
                        verify_sha256=True,
                    ),
                    progress_cb=lambda p, m: progress.append((p, m)),
                    log_cb=logs.append,
                    stage_cb=stages.append,
                )
                self.assertTrue(ok1, msg1)
                self.assertIsNotNone(bin1)
                self.assertEqual(bin1.read_bytes(), b"APPIMAGE-V0.1.2-BIN")
                self.assertTrue(os.access(bin1, os.X_OK))
                self.assertGreaterEqual(len(stages), 4)
                self.assertEqual(progress[-1][0], 100)
                self.assertTrue(all(progress[i][0] <= progress[i + 1][0] for i in range(len(progress) - 1)))
                self.assertTrue(any("SHA-256 verification passed" in line for line in logs))

                # 2. Verify detect_existing_state sees upgrade target and user rulepack
                st = mod.detect_existing_state(prefix, home=home)
                self.assertEqual(st.installed_binary, bin1)
                self.assertTrue(st.has_user_data)
                self.assertTrue(st.custom_rulepack_exists)

                # 3. Attempt upgrade with corrupted checksum -> MUST abort & preserve v0.1.2
                bad_pkg = dl / "kiviTuner_0.1.4_bad.AppImage"
                bad_pkg.write_bytes(b"CORRUPT-DATA")
                (dl / "SHA256SUMS.txt").write_text(
                    sums + f"{'0'*64}  {bad_pkg.name}\n",
                    encoding="utf-8",
                )
                ok_bad, msg_bad, _ = mod.execute_install(
                    mod.InstallPlan(
                        mode="appimage",
                        package_path=bad_pkg,
                        prefix=prefix,
                        create_desktop_shortcut=False,
                        register_mime=True,
                        verify_sha256=True,
                    )
                )
                self.assertFalse(ok_bad)
                self.assertIn("SHA-256", msg_bad)
                self.assertEqual(bin1.read_bytes(), b"APPIMAGE-V0.1.2-BIN")

                # 4. Upgrade cleanly to v0.1.3 in-place -> binary updated, user data untouched
                ok2, msg2, bin2 = mod.execute_install(
                    mod.InstallPlan(
                        mode="appimage",
                        package_path=pkg_v2,
                        prefix=prefix,
                        create_desktop_shortcut=False,
                        register_mime=True,
                        verify_sha256=True,
                    )
                )
                self.assertTrue(ok2, msg2)
                self.assertEqual(bin2.read_bytes(), b"APPIMAGE-V0.1.3-NEW-BIN")
                self.assertEqual(custom_rules.read_text(encoding="utf-8"), '{"custom": true}')
                self.assertEqual(user_proj.read_bytes(), b"USER-CALIBRATION-PROJECT-v1")
                self.assertEqual(user_prefs.read_text(encoding="utf-8"), '{"theme":"dark"}')

                desktop = prefix / "share" / "applications" / "com.kivituner.app.desktop"
                self.assertTrue(desktop.is_file())
                self.assertIn("Exec=", desktop.read_text(encoding="utf-8"))
                self.assertTrue((prefix / "share" / "mime" / "packages" / "kivituner-mime.xml").is_file())
            finally:
                if prev_home is None:
                    os.environ.pop("HOME", None)
                else:
                    os.environ["HOME"] = prev_home
                if prev_xdg_data is None:
                    os.environ.pop("XDG_DATA_HOME", None)
                else:
                    os.environ["XDG_DATA_HOME"] = prev_xdg_data
                if prev_xdg_cfg is None:
                    os.environ.pop("XDG_CONFIG_HOME", None)
                else:
                    os.environ["XDG_CONFIG_HOME"] = prev_xdg_cfg

    def test_deb_mode_respects_package_manager_conventions(self) -> None:
        mod = load_setup_module()
        with tempfile.TemporaryDirectory() as tmp:
            pkg = pathlib.Path(tmp) / "kiviTuner_0.1.3_amd64.deb"
            pkg.write_bytes(b"!<arch>\n")
            os.environ["KIVITUNER_SETUP_NO_SPAWN"] = "1"
            try:
                logs: list[str] = []
                stages: list[str] = []
                ok, msg, out = mod.execute_install(
                    mod.InstallPlan(
                        mode="deb",
                        package_path=pkg,
                        prefix=pathlib.Path(tmp) / "prefix",
                        create_desktop_shortcut=False,
                        register_mime=False,
                        verify_sha256=False,
                    ),
                    log_cb=logs.append,
                    stage_cb=stages.append,
                )
                self.assertTrue(ok, msg)
                self.assertIn("sudo apt install", msg)
                self.assertEqual(out, pkg)
                self.assertIn("System Package Manager Handoff", stages)
                self.assertTrue(any("KIVITUNER_SETUP_NO_SPAWN=1" in line for line in logs))
            finally:
                os.environ.pop("KIVITUNER_SETUP_NO_SPAWN", None)

    def test_validation_version_and_disk_space_helpers(self) -> None:
        mod = load_setup_module()
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            appimg = root / "kiviTuner_0.2.5_amd64.AppImage"
            debpkg = root / "kiviTuner_0.2.5_amd64.deb"
            appimg.write_bytes(b"APPIMAGE" * 512)
            debpkg.write_bytes(b"!<arch>\n" * 64)

            self.assertEqual(mod.detect_installer_version(appimg), "0.2.5")
            self.assertEqual(mod.detect_installer_version(debpkg), "0.2.5")
            self.assertRegex(mod.detect_installer_version(None), r"^\d+\.\d+\.\d+")

            # Missing package fails cleanly
            r_missing = mod.validate_install_inputs("appimage", str(root / "missing.AppImage"), str(root / "out"))
            self.assertFalse(r_missing.valid)
            self.assertFalse(r_missing.package_valid)

            # Extension mismatch between mode & file rejected cleanly
            r_mismatch_app = mod.validate_install_inputs("appimage", str(debpkg), str(root / "out"))
            self.assertFalse(r_mismatch_app.valid)
            self.assertIn(".deb", r_mismatch_app.package_msg)

            r_mismatch_deb = mod.validate_install_inputs("deb", str(appimg), str(root / "out"))
            self.assertFalse(r_mismatch_deb.valid)
            self.assertIn(".deb", r_mismatch_deb.package_msg)

            # Empty directory rejected in appimage mode, allowed via apt/dpkg in deb mode
            r_empty_dir = mod.validate_install_inputs("appimage", str(appimg), "   ")
            self.assertFalse(r_empty_dir.valid)
            self.assertFalse(r_empty_dir.dir_valid)

            # File path as directory rejected
            r_file_dir = mod.validate_install_inputs("appimage", str(appimg), str(appimg))
            self.assertFalse(r_file_dir.valid)
            self.assertFalse(r_file_dir.dir_valid)

            # Valid AppImage & Deb inputs report exact target and positive free bytes
            r_ok_app = mod.validate_install_inputs("appimage", str(appimg), str(root / "new_prefix"))
            self.assertTrue(r_ok_app.valid, r_ok_app.dir_msg)
            self.assertEqual(r_ok_app.resolved_target, root / "new_prefix" / "bin" / "kivituner.AppImage")
            self.assertIsNotNone(r_ok_app.free_bytes)
            self.assertGreater(r_ok_app.free_bytes, 0)

            r_ok_deb = mod.validate_install_inputs("deb", str(debpkg), str(root / "ignored"))
            self.assertTrue(r_ok_deb.valid, r_ok_deb.package_msg)
            self.assertEqual(r_ok_deb.resolved_target, pathlib.Path("/usr/bin/kivituner"))

    def test_no_em_dash_version_sync_and_self_check_cli(self) -> None:
        raw = SETUP_PATH.read_text(encoding="utf-8")
        self.assertNotIn("\u2014", raw)
        self.assertNotIn("0.1.4", raw)
        mod = load_setup_module()
        pkg_ver = (
            pathlib.Path(__file__).resolve().parents[2] / "package.json"
        ).read_text(encoding="utf-8")
        self.assertIn(f'"version": "{mod.FALLBACK_VERSION}"', pkg_ver)
        proc = subprocess.run(
            [sys.executable, str(SETUP_PATH), "--self-check"],
            check=True,
            capture_output=True,
            text=True,
        )
        self.assertIn("kivituner-setup ok", proc.stdout)


if __name__ == "__main__":
    unittest.main()
