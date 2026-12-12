# Arch package recipes

The stable recipe is generated from a verified GitHub release archive. The recipe pins that archive by SHA-256, preserves its inventory and installs it under `/usr/lib/machineroom/runtime`. The two static binaries are exposed in `/usr/bin`. The compatibility link `/usr/share/machineroom` resolves to the same payload.

```bash
archive=machineroom-VERSION.tar.gz
gh attestation verify "$archive" --repo Soluciones-Alexendros/machineroom
bash packaging/arch/render-release-recipe.sh "$archive" > PKGBUILD
makepkg --printsrcinfo > .SRCINFO
makepkg --verifysource
makepkg
```

Use the version of an archive that contains the Rust binaries and these packaging files. The development recipe in `git/PKGBUILD` builds from the upstream default branch with the musl target and generates a local inventory. Its output follows the development checkout.

Either package provides `mr` and `mr-mcp` (the legacy `machineroom-install` wrapper was retired in 12.0.0). The package tree was already authenticated by makepkg/pacman, but it carries no `SHA256SUMS` next to it, so the runtime installer needs the explicit opt-in: run `mr install --source /usr/share/machineroom --allow-unauthenticated` to provision a separate rollback-capable user runtime from the packaged release. If your user runtime is newer than the packaged release, that install is refused as a downgrade unless you also pass `--allow-downgrade`. The runtime installer manages user data separately from pacman. Python compatibility commands and skill scripts can use the optional `uv` dependency.

## Diagnostics

The pacman hook records successful upgrades of the listed Arch packages in a root-owned marker under `/run`. A subscribed systemd user manager runs the runtime integrity and sandbox checks after the marker changes. The daily timer catches changes made while the user manager was inactive. Clients installed through npm, mise or standalone installers are covered by the timer.

| File                                                                                | Package destination         |
| ----------------------------------------------------------------------------------- | --------------------------- |
| `90-machineroom-doctor.hook`                                                        | `/usr/share/libalpm/hooks/` |
| `machineroom-doctor.service`, `machineroom-doctor.path`, `machineroom-doctor.timer` | `/usr/lib/systemd/user/`    |

The user service validates the package inventory, checks a user runtime if present, and runs the sandbox preflight. Enable the units from the user session.

```bash
systemctl --user enable --now machineroom-doctor.path machineroom-doctor.timer
systemctl --user start machineroom-doctor.service
journalctl --user -u machineroom-doctor.service
```

Disable the path and timer before uninstalling the integration. Pacman owns the files listed above. The user runtime and project state have an independent lifecycle.
