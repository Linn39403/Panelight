# Distribution review

Run this review from the candidate source revision. Extract each archive into a
new directory before launching it. Keep reports outside the extraction directory
and repeat the review for every platform and edition.

```sh
python3 -m unittest discover -s scripts -p 'test_audit_distribution.py'
python3 scripts/audit_distribution.py Lite "$LITE_DIR" > lite-inventory.json
python3 scripts/audit_distribution.py AI "$AI_DIR" > ai-inventory.json
python3 scripts/audit_distribution.py web dist/web > web-inventory.json
```

Run the web audit on the Linux web builder. Save the JSON with the candidate SHA,
target triple, archive checksum and `Cargo.lock`. The report records file hashes
and normal dependencies with their declared license. Compare each crate with its
lockfile checksum and review every required license text in `ThirdPartyNotices.txt`
or `licenses.txt`. Header coverage alone does not establish permission or
completeness.

## Manual review

- Inspect embedded fonts, icons, sample art and PDF fallback assets. Record each
  origin, version, license and required attribution. The sample-art provenance is
  in [`ART_PROMPTS.md`](../assets/sample/ART_PROMPTS.md).
- AI includes the pinned [Manga Panel Detector weights](https://huggingface.co/forkger/manga-panel-rfdetr/tree/4affe8220ac7869e8b0ae9469364147ab9e7d7a5).
  Keep [`LICENSE`](../assets/model/LICENSE), [`NOTICE`](../assets/model/NOTICE)
  and [`ONNXRuntime.txt`](../assets/model/ONNXRuntime.txt) with the model. The
  model page identifies the weights as Apache-2.0 and requires attribution to
  forkger and Manga109-s. Verify any dataset restrictions separately before
  making commercial-use claims.
- AI uses `ort` and `ort-sys` 2.0.0-rc.12. Verify the linked ONNX Runtime version
  and every native library in the build record against the upstream notice.
  Check static linkage separately. Lite and web must exclude the model and
  inference runtime. File names cannot detect a renamed or embedded binary.

Hold an affected package when origin, permission or required attribution remains
unclear. Record the reviewer, artifact hash, decision and supporting link in #13.
