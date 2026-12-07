# Machineroom pilot — formal exceptions

Linked machine-readable entries: [`../../exceptions.yaml`](../../exceptions.yaml).

### Exception ID: EXC-20251206-01

- Product / criterion: machineroom / `DIST-ARCH-001`
- Verdict substituted: `not_applicable`
- Owner: operaciones@alexendros.dev
- Expires: 2027-06-30
- Evidence / links: Wave B debt burn-down PR; `linux-arch` adapter remains inactive (F2); `distro-smoke` + `arch-canary-manual` stay CI-owned.
- Removal condition: activate `linux-arch` offline adapter with VM/chroot evidence **or** expire and re-open as UNKNOWN (never auto-renew).
