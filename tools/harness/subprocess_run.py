"""Process-group helper shared by harness adapters."""

from __future__ import annotations

import os
import signal
import subprocess


def kill_process_group(process: subprocess.Popen[str]) -> None:
    if process.poll() is None:
        os.killpg(process.pid, signal.SIGKILL)
