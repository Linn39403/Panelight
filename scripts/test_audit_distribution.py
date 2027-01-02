import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from audit_distribution import audit, dependency_inventory, digest


class DistributionAuditTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.rows = [("image", "v0.25.0", "MIT OR Apache-2.0")]
        (self.root / "ThirdPartyNotices.txt").write_text(
            "image v0.25.0 MIT OR Apache-2.0\n"
        )

    def test_lite_reports_hashes_and_rejects_ai_payloads(self):
        result = audit(self.root, "Lite", self.rows)
        self.assertEqual(result["files"]["ThirdPartyNotices.txt"],
                         digest(self.root / "ThirdPartyNotices.txt"))
        payload = self.root / "panels.onnx"
        payload.write_bytes(b"unexpected")
        with self.assertRaisesRegex(ValueError, "Unexpected AI"):
            audit(self.root, "Lite", self.rows)

    def test_web_requires_all_dependency_headers(self):
        (self.root / "ThirdPartyNotices.txt").rename(self.root / "licenses.txt")
        audit(self.root, "web", self.rows)
        with self.assertRaisesRegex(ValueError, "Missing dependency"):
            audit(self.root, "web", [("image", "v0.26.0", "MIT")])

    def test_ai_checks_pinned_weights_and_model_documents(self):
        source = self.root / "source"
        (source / "scripts").mkdir(parents=True)
        (source / "assets/model").mkdir(parents=True)
        model = self.root / "panels.onnx"
        model.write_bytes(b"known")
        checksum = digest(model)
        (source / "scripts/fetch-model.sh").write_text(f"sha={checksum}\n")
        for name in ("LICENSE", "NOTICE", "ONNXRuntime.txt"):
            (source / "assets/model" / name).write_text(name)
            (self.root / name).write_text(name)
        audit(self.root, "AI", self.rows, source)
        model.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Unexpected AI weights"):
            audit(self.root, "AI", self.rows, source)

    @patch("subprocess.check_output")
    def test_inventory_rejects_missing_license(self, check_output):
        check_output.return_value = (
            "panelight v0.5.2 MIT\n"
            "image v0.25.0 MIT OR Apache-2.0 (*)\n"
        )
        self.assertEqual(dependency_inventory("Lite"), self.rows)
        check_output.return_value = "unknown v1.0.0\n"
        with self.assertRaisesRegex(ValueError, "no declared license"):
            dependency_inventory("AI")
