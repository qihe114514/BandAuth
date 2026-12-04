# Aeris UI Vendor Notes

- Upstream: https://github.com/ClaralightDesign/Aeris-UI
- Revision: `749f67e5ffe85a80fcc1b67872469bfac38acfcd`
- License: AGPL-3.0-only; see `LICENSE`.
- Local change: `band-11` selects Band 11 UI code without selecting a firmware backend. BandTOTP selects the exact Canopus firmware backend from its Cargo target feature. Preserve this separation when updating upstream files.
- Local change: Cargo loads the Canopus dependency from the [vendored SDK](../canopus/UPSTREAM.md).
