# Aeris UI Vendor Notes

- Upstream: https://github.com/ClaralightDesign/Aeris-UI
- Revision: `309ce0194c8d2d90dc56ff2a6c5fcf6299f7dc52`
- License: AGPL-3.0-only; see `LICENSE`.
- Local change: `band-11` selects Band 11 UI code without selecting a firmware backend. BandTOTP selects the exact Canopus firmware backend from its Cargo target feature. Preserve this separation when updating upstream files.
