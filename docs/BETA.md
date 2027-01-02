# Public beta decision

**Hold** until candidate packages, permissions and hands-on feedback are reviewed.
Preparation does not authorize publication. Record the candidate SHA, tag,
download URLs, `SHA256SUMS` link, reviewer and decision date here before an
announcement.

## Evidence

- [Export safety](https://github.com/Linn39403/Panelight/pull/28)
- [Detection accuracy and performance](https://github.com/Linn39403/Panelight/pull/29)
- [Four-hour endurance](https://github.com/Linn39403/Panelight/actions/runs/53241422843)
- [Browser checks](https://github.com/Linn39403/Panelight/actions/runs/53248039735)
- [Packaged desktop checks](https://github.com/Linn39403/Panelight/actions/runs/53248039882)
- [Distribution review](DISTRIBUTION.md) and [validation procedures](VALIDATION.md)

## Release gates

- [ ] Clear data-loss defects and unresolved distribution permissions.
- [ ] On clean Linux x64, Windows x64 and Apple Silicon machines, download both
  editions from the candidate URLs. Compare the entire digest with `SHA256SUMS`,
  extract all files, open the bundled sample offline, restart and verify saved
  progress. Record each result.
- [ ] Test the hosted demo from a fresh profile, then reload offline after
  caching. Check Safari, iOS and Android. Verify physical wheel, trackpad,
  display scaling and file-dialog behavior separately from hosted CI.
- [ ] Recruit 5–10 independent readers across supported platforms. Record OS,
  edition, candidate SHA, steps, expected and actual behavior, severity, issue
  link and retest result. Close or document a deferral owner for every
  nonblocking defect.

## Known limits

Lite uses local detection without the ONNX runtime. AI adds a bundled detector
and uses more memory. Both work offline. Panel order can need manual correction.
Use a new export name in shared folders. Browser storage may be cleared, so
export edits before leaving. Actual Safari, iOS, Android and physical-device
behavior remain hands-on checks.

For a short demo, use only `Last Train to Orbit`. Open the sample, switch from
page to guided reading, navigate with the wheel, show a panel correction and
reopen at the saved position. Attach the reviewed recording, final notes,
checksums and feedback summary before announcing.
