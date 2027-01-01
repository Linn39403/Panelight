import tempfile
import unittest
from pathlib import Path

from bench import compare, distribution, score
from panel_cases import scene


class BenchTests(unittest.TestCase):
    def test_matching(self):
        a, b = [0, 0, 8, 8], [8, 0, 16, 8]
        page = dict(panels=[a, b], dialogue=[[0, [2, 6, 6, 8]]])
        self.assertEqual(score(page, [a, b])["ordered"], 1)
        self.assertEqual(score(page, [b])["clipped"], 1)
        self.assertEqual(score(page, [a, a])["matched"], 1)
        self.assertEqual(score(page, [b, a])["ordered"], 0)
        self.assertEqual(score(page, [b, a])["complete"], 1)
        cropped = score(page, [[0, 0, 8, 4], b])
        self.assertEqual(cropped["matched"], 2)
        self.assertEqual(cropped["clipped"], 1)

    def test_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "page.png"
            title = scene("title", 0, path)
            self.assertFalse(score(title, [[0, 0, 80, 90]] * 6)["exact"])
            page = scene("crossing", 49, path)
            boxes = [box.copy() for box in page["panels"]]
            self.assertEqual(len(boxes), 10)
            boxes[5][1] -= 4
            self.assertEqual(score(page, boxes)["clipped"], 0)
            boxes[6][3] -= 48
            self.assertEqual(score(page, boxes)["clipped"], 1)

    def test_delay_and_noise(self):
        def report(delay):
            return dict(host="same", edition="Lite",
                        timings={"step": distribution([1 + delay] * 20)})
        self.assertIn("median +20.000000", compare(report(0), report(20))[0])
        self.assertTrue(distribution([1] * 18 + [10, 11])["noisy"])
        self.assertIn("skipped", compare(report(0), dict(report(20), host="other"))[0])
        with self.assertRaises(ValueError):
            compare(report(0), dict(report(0), dataset="changed"))


if __name__ == "__main__":
    unittest.main()
