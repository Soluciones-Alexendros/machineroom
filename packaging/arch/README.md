# Arch diagnostics integration

The pacman hook records successful upgrades of the listed Arch packages in a root-owned marker under `/run`. A subscribed systemd user manager runs the runtime integrity and sandbox checks after the marker changes. The daily timer catches changes made while the user manager was inactive. Clients installed through npm, mise or standalone installers are covered by the timer.

| File                                                                                | Package destination         |
| ----------------------------------------------------------------------------------- | --------------------------- |
| `90-machineroom-doctor.hook`                                                        | `/usr/share/libalpm/hooks/` |
| `machineroom-doctor.service`, `machineroom-doctor.path`, `machineroom-doctor.timer` | `/usr/lib/systemd/user/`    |

Install the diagnostic files together with the Arch package and provision a verified user runtime containing `bin/mr`. Enable the units from the user session.

```bash
systemctl --user enable --now machineroom-doctor.path machineroom-doctor.timer
systemctl --user start machineroom-doctor.service
journalctl --user -u machineroom-doctor.service
```

Disable the path and timer before uninstalling the integration. Pacman owns the files listed above. The user runtime and project state have an independent lifecycle.
