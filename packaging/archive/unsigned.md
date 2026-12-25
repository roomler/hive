## This release is not signed

The builds of phase 1 carry no signature of a publisher. Each archive has its checksum in
`SHA256SUMS` beside it, and an attestation of where it was built, which `gh attestation verify
<archive> --repo {repository} --signer-workflow {repository}/.github/workflows/release.yml
--source-ref refs/tags/v{version}` checks: its last two options take only an attestation that the
workflow of a release made from the tag of this version. What each system shows:

- **Windows.** A browser may warn about a download that few people fetched. SmartScreen may show
  "Windows protected your PC" when the program is first run from the download: "More info", then
  "Run anyway". Smart App Control, where it is on, refuses a program without a signature, and has
  no exception for one program. Endpoint protection may hold the program for a scan on its first
  start. `hive setup` copies the program into a new file, so the mark of the download stays on the
  download.
- **macOS.** Gatekeeper refuses a program from the internet that Apple has not notarised: "cannot
  be opened because Apple cannot check it for malicious software". Run `xattr -d
  com.apple.quarantine ./hive` in the folder of the archive, or allow it once under System
  Settings, Privacy and Security, "Open Anyway". The program carries the ad hoc signature of its
  build, which Apple silicon requires. `hive setup` copies it into a new file without the mark.
- **Linux.** The system says nothing of that. Check the archive against `SHA256SUMS` and its
  attestation before you run it.
